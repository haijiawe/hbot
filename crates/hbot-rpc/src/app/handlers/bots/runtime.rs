//! bot 运行态与会话/作业/等待视图，以及实时状态合成。
//!
//! 从 `bots.rs` 拆出；读 `AppState` + store。作业重试/取消、工单状态与玩家对局清理
//! 是这里仅有的写操作，均为明确状态守卫后的窄写；其余视图只读。

use std::sync::Arc;

use hbot_bot::BotSnapshot;
use hbot_code::manifest;
use hbot_core::{BotId, BotStatus, ConversationId, HbotError, JobId, Timestamp};
use hbot_store::{BOT_STATUS_DEGRADED, JobRow};

use crate::app::AppState;
use crate::app::handlers::failed;
use crate::app::runtime::onebot::PLATFORM;
use crate::app::store_failed;
use crate::dto::{
    BotHistoryMessage, BotKvEntryView, BotKvSnapshotView, BotPlayerClearResult, BotRuntimeView,
    BotSummary, ConversationSummary, FeatureDefaultView, FeatureView, JobView, LogLevel,
    ProjectFeatureView, Response, TicketView, WaitView,
};

use super::{MAX_BOT_KV_LIMIT, MAX_VIEW_LIMIT, project_name};

pub(super) fn capabilities_of(manifest: &manifest::Manifest) -> Vec<String> {
    let capabilities = &manifest.capabilities;
    let mut out = Vec::new();
    if capabilities.ai {
        out.push("ai".to_owned());
    }
    if capabilities.kv() {
        out.push("kv".to_owned());
    }
    if capabilities.history() {
        out.push("history".to_owned());
    }
    if capabilities.sql() {
        out.push("sql".to_owned());
    }
    if capabilities.session() {
        out.push("session".to_owned());
    }
    let files = capabilities.files();
    if files.read {
        out.push("files.read".to_owned());
    }
    if files.write {
        out.push("files.write".to_owned());
    }
    if capabilities.send {
        out.push("send".to_owned());
    }
    if capabilities.notify.is_some() {
        out.push("notify".to_owned());
    }
    for spec in &capabilities.timer {
        out.push(format!("timer:{}", spec.name));
    }
    for spec in &capabilities.jobs {
        out.push(format!("job:{}", spec.name));
    }
    for route in &capabilities.webhook {
        out.push(format!("webhook:{}", route.path));
    }
    out
}

/// 读一个 bot 的运行态读模型（`bot_runtime`）。
///
/// 与 `bot_list` 一样，**不补建**任何行：`bots.json` 里声明但没启动过的 bot 仍返回
/// 一个"停着"的对象（这样启动台能先画出卡片）；只有既不在库里、也不在声明里时才
/// `-32001`。指标字段全部按"有没有 supervisor 快照"决定，不用 0 顶替未知。
pub async fn bot_runtime(state: &AppState, bot_id: BotId) -> Response {
    let store = Arc::clone(state.store());
    let row = match state
        .blocking(move || {
            let bot = store.get_bot(&bot_id).map_err(store_failed)?;
            let status = store.get_bot_status(&bot_id).map_err(store_failed)?;
            Ok((bot, status))
        })
        .await
    {
        Ok(row) => row,
        Err(error) => return failed(error),
    };

    let declared = state.project_root().and_then(|root| {
        crate::app::runtime::config::declared_bots(&root)
            .into_iter()
            .find(|entry| entry.id == bot_id)
    });
    let (name, platform) = match row.0 {
        Some(bot) => (bot.name, bot.platform),
        None => match declared {
            Some(entry) => (
                entry.name.unwrap_or_else(|| {
                    state
                        .project_root()
                        .map(|root| project_name(&root))
                        .unwrap_or_else(|| "未命名 bot".to_owned())
                }),
                entry.platform.unwrap_or_else(|| PLATFORM.to_owned()),
            ),
            None => {
                return failed(HbotError::not_found("bot", bot_id.to_string()));
            }
        },
    };

    let status = live_status(state, bot_id, row.1.as_ref().map(|row| row.status.as_str()));
    let started_at = state.bots().started_at(&bot_id);
    let snapshot = state.bots().supervisor_of(&bot_id).map(|s| s.snapshot());
    let runtime = runtime_view(
        bot_id,
        name,
        platform,
        status,
        RuntimeFacts {
            started_at,
            snapshot,
            isolate_usage: state.bots().isolate_usage(&bot_id),
            isolate_cpu_nanos: state.bots().isolate_cpu_nanos(&bot_id),
            diagnostics: state.bots().diagnostics(&bot_id),
            now: state.clock().now(),
        },
    );
    match serde_json::to_value(runtime) {
        Ok(value) => Response::with_data(value),
        Err(error) => failed(HbotError::internal(format!(
            "bot_runtime 序列化失败：{error}"
        ))),
    }
}

/// 运行态视图的四个时间 / 快照输入。收在一组，避免 `runtime_view` 参数越界。
pub(super) struct RuntimeFacts {
    pub(super) started_at: Option<Timestamp>,
    pub(super) snapshot: Option<BotSnapshot>,
    pub(super) isolate_usage: Option<(u64, u32)>,
    pub(super) isolate_cpu_nanos: Option<u64>,
    pub(super) diagnostics: crate::app::bots::BotDiagnostics,
    pub(super) now: Timestamp,
}

/// 把 `BotSnapshot` + 启动时间折叠成 UI 的读模型。
///
/// `snapshot` 为 `None` 表示这个 bot 没有在跑的 supervisor：所有运行指标都留 `null`
/// （而不是 0），UI 据此显示 `—`。`status` 仍以调用方传入的活跃态为准。
pub(super) fn runtime_view(
    bot_id: BotId,
    name: String,
    platform: String,
    status: BotStatus,
    facts: RuntimeFacts,
) -> BotRuntimeView {
    let RuntimeFacts {
        started_at,
        snapshot,
        isolate_usage,
        isolate_cpu_nanos,
        diagnostics,
        now,
    } = facts;
    let (uptime_ms, uptime_sec) = match (snapshot.as_ref(), started_at) {
        (Some(_), Some(start)) => {
            let elapsed = now.unix_millis().saturating_sub(start.unix_millis());
            (
                Some(elapsed),
                Some(u64::try_from(elapsed / 1000).unwrap_or(u64::MAX)),
            )
        }
        _ => (None, None),
    };
    let queue_depth = snapshot
        .as_ref()
        .map(|s| u64::try_from(s.queue_depth).unwrap_or(u64::MAX));
    let startup_steps = snapshot
        .as_ref()
        .map(|s| {
            s.startup_steps
                .iter()
                .map(|step| step.as_str().to_owned())
                .collect()
        })
        .unwrap_or_default();
    let consecutive_failures = snapshot.as_ref().map(|s| s.consecutive_failures);
    let degraded = snapshot
        .as_ref()
        .map(|s| s.degraded)
        .or_else(|| (status == BotStatus::Degraded).then_some(true));
    let restored_outbound = snapshot
        .as_ref()
        .map(|s| u64::try_from(s.restored_outbound).unwrap_or(u64::MAX));
    let outbox = snapshot.as_ref().and_then(|s| s.outbox);
    // 平均 CPU：各 isolate 线程从启动到当前（含模块求值 / onStart / 命令）
    // 累计的 CPU / 本轮运行时长。不是瞬时占用，但它是按 Bot 拆出来的真实线程
    // CPU，不是“宿主总量除以 Bot 数”的假值。
    // 不 clamp：单个 isolate 最多 100%，两个并发 isolate 可以到 200%，钳到
    // 100 会把“两个会话同时跑”的真实负载抹掉。
    let cpu_percent = match (snapshot.as_ref(), uptime_ms, isolate_cpu_nanos) {
        (Some(_), Some(ms), Some(nanos)) if ms > 0 => {
            let percent = (nanos as f64) / (ms as f64 * 1_000_000.0) * 100.0;
            Some(percent as f32)
        }
        _ => None,
    };

    BotRuntimeView {
        bot_id,
        name,
        platform,
        status,
        started_at: snapshot.as_ref().and(started_at),
        uptime_sec,
        host_pid: snapshot.as_ref().map(|_| std::process::id()),
        isolate_memory_bytes: snapshot
            .as_ref()
            .and_then(|_| isolate_usage.map(|(bytes, _)| bytes)),
        isolate_count: snapshot
            .as_ref()
            .and_then(|_| isolate_usage.map(|(_, count)| count)),
        cpu_percent,
        queue_depth,
        startup_steps,
        consecutive_failures,
        degraded,
        restored_outbound,
        outbox_sent: outbox.map(|stats| stats.sent),
        outbox_retried: outbox.map(|stats| stats.retried),
        outbox_failed: outbox.map(|stats| stats.failed),
        last_error: diagnostics.last_error,
        last_error_at: diagnostics.last_error_at,
        recent_events: diagnostics.events,
    }
}

/// 用 `BotSummary` + 本进程 registry 折叠出一份运行态视图。
///
/// 巡检快照要逐 bot 取运行指标，但不该为每个 bot 再查一次数据库：状态已在
/// `collect_summaries` 里读过，这里只补 supervisor 的启动时刻与快照。
pub(crate) fn runtime_for_summary(
    state: &AppState,
    summary: &BotSummary,
    now: Timestamp,
) -> BotRuntimeView {
    let started_at = state.bots().started_at(&summary.bot_id);
    let snapshot = state
        .bots()
        .supervisor_of(&summary.bot_id)
        .map(|s| s.snapshot());
    runtime_view(
        summary.bot_id,
        summary.name.clone(),
        summary.platform.clone(),
        summary.status,
        RuntimeFacts {
            started_at,
            snapshot,
            isolate_usage: state.bots().isolate_usage(&summary.bot_id),
            isolate_cpu_nanos: state.bots().isolate_cpu_nanos(&summary.bot_id),
            diagnostics: state.bots().diagnostics(&summary.bot_id),
            now,
        },
    )
}

/// 列出某个 bot 已登记的会话（`bot_conversations`）。
///
/// 这是 UI 拿 `conversationId` 的正路：`bot_inject` 必须给它，而 `bot_start` 的
/// 返回是 `null`。此前 UI 只能正则匹配 `bot_start` 落的那行 info 日志。
///
/// 语义（与 `dto/mod.rs` 的形状表一致）：
///
/// * **bot 行不存在** → `-32001`，`data = {entity:"bot", id:"<bot_id>"}`。这条命令的
///   输入只有 `bot_id`，bot 行在不在就是它能判断的全部；不额外引入"项目未打开"分支
///   （那是 `bot_list` 的语义，它的输入是"当前项目"）。
/// * **bot 存在但一个会话都没有** → 成功 + **空数组**。空数组是"还没人跟它说过话"
///   这个正常状态：不是错误，也不是 `null`（`null` 会让 UI 的 `for … of` 直接炸）。
/// * **`kind` 原样透传**库里的字符串。契约里它是开放字符串（`private`/`group`/`channel`），
///   在这里发明枚举或归一化，等于平台每多一种会话形态就要先改这条命令。
/// * 顺序由存储层固定为 `(kind, external_id)`（见 `Store::list_conversations_for_bot`），
///   这里不再排序——否则两处排序规则迟早分叉。
pub async fn bot_conversations(state: &AppState, bot_id: BotId) -> Response {
    let store = Arc::clone(state.store());
    // 一次 spawn_blocking 里查两件事：bot 行 + 会话表。拆成两次 await 会落在不同的
    // 快照上（bot 刚被删、会话还在），而这里没有并发收益可言。
    let rows = state
        .blocking(move || {
            if store.get_bot(&bot_id).map_err(store_failed)?.is_none() {
                return Err(HbotError::not_found("bot", bot_id.to_string()));
            }
            store
                .list_conversations_for_bot(&bot_id)
                .map_err(store_failed)
        })
        .await;

    let rows = match rows {
        Ok(rows) => rows,
        Err(error) => return failed(error),
    };

    let summaries: Vec<ConversationSummary> = rows
        .into_iter()
        .map(|row| ConversationSummary {
            conversation_id: row.id,
            external_id: row.external_id,
            kind: row.kind,
        })
        .collect();

    match serde_json::to_value(summaries) {
        Ok(value) => Response::with_data(value),
        Err(error) => failed(HbotError::internal(format!(
            "bot_conversations 序列化失败：{error}"
        ))),
    }
}

/// 列当前项目的全部功能包（`project_features`）。
///
/// 这是项目共享目录，不依赖 bot / conversation：只读 `src/features/*/feature.json`，
/// 不查 `bot_features`，也不把某个会话的覆盖值混进来。项目没有 `src/features/`
/// 时返回空数组；清单非法时按 `-32002` 拒绝，不静默跳过。
pub async fn project_features(state: &AppState) -> Response {
    let root = match state.project_root() {
        Some(root) => root,
        None => return failed(HbotError::invalid("没有打开项目：无法读取功能包清单")),
    };
    let result = state
        .blocking(move || {
            let registry = hbot_code::FeatureRegistry::load(&root)
                .map_err(|error| HbotError::invalid(format!("功能包清单非法：{error}")))?;
            Ok::<Vec<ProjectFeatureView>, HbotError>(
                registry
                    .features()
                    .iter()
                    .map(|manifest| ProjectFeatureView {
                        id: manifest.id.clone(),
                        name: manifest.name.clone(),
                        description: manifest.description.clone(),
                        default_enabled: manifest.default_enabled,
                        commands: manifest.commands.clone(),
                        capabilities: manifest.capabilities.clone(),
                        manifest_path: format!(
                            "{}/{}/{}",
                            hbot_code::FEATURES_DIR,
                            manifest.id,
                            hbot_code::FEATURE_FILE
                        ),
                        source_path: format!(
                            "{}/{}/index.ts",
                            hbot_code::FEATURES_DIR,
                            manifest.id
                        ),
                    })
                    .collect(),
            )
        })
        .await;
    match result {
        Ok(rows) => match serde_json::to_value(rows) {
            Ok(value) => Response::with_data(value),
            Err(error) => failed(HbotError::internal(format!(
                "project_features 序列化失败：{error}"
            ))),
        },
        Err(error) => failed(error),
    }
}

/// 列一个会话的功能包开关与配置（`bot_features`）。
///
/// 清单来自项目 `src/features/*/feature.json`；状态按「本会话覆盖 > 当前 Bot 默认 >
/// 清单默认」合成。`botEnabled` / `botUpdatedAt` 描述中间层，`updatedAt` 只表示本会话
/// 覆盖。功能包被删掉后遗留的覆盖行不会出现在结果里。
pub async fn bot_features(
    state: &AppState,
    bot_id: BotId,
    conversation_id: ConversationId,
) -> Response {
    match feature_views(state, bot_id, conversation_id).await {
        Ok(views) => match serde_json::to_value(views) {
            Ok(value) => Response::with_data(value),
            Err(error) => failed(HbotError::internal(format!(
                "bot_features 序列化失败：{error}"
            ))),
        },
        Err(error) => failed(error),
    }
}

/// 列当前 Bot 的功能包默认开关与配置（`bot_feature_defaults`）。
///
/// 跨会话共享；`updatedAt === null` 表示没有 Bot 默认行、仍跟随清单 `defaultEnabled`。
pub async fn bot_feature_defaults(state: &AppState, bot_id: BotId) -> Response {
    match feature_default_views(state, bot_id).await {
        Ok(views) => match serde_json::to_value(views) {
            Ok(value) => Response::with_data(value),
            Err(error) => failed(HbotError::internal(format!(
                "bot_feature_defaults 序列化失败：{error}"
            ))),
        },
        Err(error) => failed(error),
    }
}

/// 改一个会话的功能包开关与配置（`bot_feature_set`）。
///
/// `config = None` 表示保留原配置；没有本会话行时，从当前 Bot 默认配置播种（仍没有
/// 则为 `{}`）。`Some` 必须是 JSON 对象。写完返回该会话的完整视图。
pub async fn bot_feature_set(
    state: &AppState,
    bot_id: BotId,
    conversation_id: ConversationId,
    feature_id: String,
    enabled: bool,
    config: Option<serde_json::Value>,
) -> Response {
    let root = match state.project_root() {
        Some(root) => root,
        None => return failed(HbotError::invalid("没有打开项目：无法读取功能包清单")),
    };
    let store = Arc::clone(state.store());
    let now = state.clock().now().unix_millis();
    let write = {
        let feature_id = feature_id.clone();
        state
            .blocking(move || {
                let manifest = hbot_code::FeatureRegistry::load(&root)
                    .map_err(|error| HbotError::invalid(format!("功能包清单非法：{error}")))?;
                if manifest.get(&feature_id).is_none() {
                    return Err(HbotError::invalid(format!(
                        "项目里没有功能包 `{feature_id}`；先在 src/features/{feature_id}/feature.json 写清单"
                    )));
                }
                ensure_feature_target(&store, &bot_id, &conversation_id)?;
                let existing = store
                    .list_bot_features(&bot_id, &conversation_id)
                    .map_err(store_failed)?
                    .into_iter()
                    .find(|row| row.feature_id == feature_id);
                let config_json = match config {
                    Some(value) => serialize_config("功能包 config", value)?,
                    None => match existing {
                        Some(row) => row.config_json,
                        None => {
                            let defaults = store
                                .list_bot_feature_defaults(&bot_id)
                                .map_err(store_failed)?;
                            defaults
                                .into_iter()
                                .find(|row| row.feature_id == feature_id)
                                .and_then(|row| config_object(&row.config_json))
                                .and_then(|value| serde_json::to_string(&value).ok())
                                .unwrap_or_else(|| "{}".to_owned())
                        }
                    },
                };
                store
                    .set_bot_feature(
                        &bot_id,
                        &conversation_id,
                        &feature_id,
                        enabled,
                        &config_json,
                        now,
                    )
                    .map_err(store_failed)
            })
            .await
    };
    if let Err(error) = write {
        return failed(error);
    }
    match feature_views(state, bot_id, conversation_id).await {
        Ok(views) => match serde_json::to_value(&views) {
            Ok(value) => Response::with_data(value),
            Err(error) => failed(HbotError::internal(format!(
                "bot_feature_set 序列化失败：{error}"
            ))),
        },
        Err(error) => failed(error),
    }
}

/// 删除一个会话的功能包覆盖，恢复到当前 Bot 默认（`bot_feature_reset`）。
///
/// 覆盖不存在时幂等成功；功能包 id 必须仍存在于项目清单，否则 `-32004`。
/// 写完返回该会话的完整视图。
pub async fn bot_feature_reset(
    state: &AppState,
    bot_id: BotId,
    conversation_id: ConversationId,
    feature_id: String,
) -> Response {
    let root = match state.project_root() {
        Some(root) => root,
        None => return failed(HbotError::invalid("没有打开项目：无法读取功能包清单")),
    };
    let store = Arc::clone(state.store());
    let write = {
        let feature_id = feature_id.clone();
        state
            .blocking(move || {
                let registry = hbot_code::FeatureRegistry::load(&root)
                    .map_err(|error| HbotError::invalid(format!("功能包清单非法：{error}")))?;
                if registry.get(&feature_id).is_none() {
                    return Err(HbotError::invalid(format!(
                        "项目里没有功能包 `{feature_id}`；先在 src/features/{feature_id}/feature.json 写清单"
                    )));
                }
                ensure_feature_target(&store, &bot_id, &conversation_id)?;
                store
                    .delete_bot_feature(&bot_id, &conversation_id, &feature_id)
                    .map_err(store_failed)
            })
            .await
    };
    if let Err(error) = write {
        return failed(error);
    }
    match feature_views(state, bot_id, conversation_id).await {
        Ok(rows) => match serde_json::to_value(&rows) {
            Ok(value) => Response::with_data(value),
            Err(error) => failed(HbotError::internal(format!(
                "bot_feature_reset 序列化失败：{error}"
            ))),
        },
        Err(error) => failed(error),
    }
}

/// 改当前 Bot 的功能包默认开关与配置（`bot_feature_default_set`）。
///
/// `config = None` 保留原 Bot 默认配置；`Some` 必须是 JSON 对象。写完返回默认层完整视图。
pub async fn bot_feature_default_set(
    state: &AppState,
    bot_id: BotId,
    feature_id: String,
    enabled: bool,
    config: Option<serde_json::Value>,
) -> Response {
    let root = match state.project_root() {
        Some(root) => root,
        None => return failed(HbotError::invalid("没有打开项目：无法读取功能包清单")),
    };
    let store = Arc::clone(state.store());
    let now = state.clock().now().unix_millis();
    let write = {
        let feature_id = feature_id.clone();
        state
            .blocking(move || {
                let registry = hbot_code::FeatureRegistry::load(&root)
                    .map_err(|error| HbotError::invalid(format!("功能包清单非法：{error}")))?;
                if registry.get(&feature_id).is_none() {
                    return Err(HbotError::invalid(format!(
                        "项目里没有功能包 `{feature_id}`；先在 src/features/{feature_id}/feature.json 写清单"
                    )));
                }
                ensure_bot(&store, &bot_id)?;
                let existing = store
                    .list_bot_feature_defaults(&bot_id)
                    .map_err(store_failed)?
                    .into_iter()
                    .find(|row| row.feature_id == feature_id);
                let config_json = match config {
                    Some(value) => serialize_config("功能包默认 config", value)?,
                    None => existing
                        .map(|row| row.config_json)
                        .unwrap_or_else(|| "{}".to_owned()),
                };
                store
                    .set_bot_feature_default(
                        &bot_id,
                        &feature_id,
                        enabled,
                        &config_json,
                        now,
                    )
                    .map_err(store_failed)
            })
            .await
    };
    if let Err(error) = write {
        return failed(error);
    }
    match feature_default_views(state, bot_id).await {
        Ok(views) => match serde_json::to_value(&views) {
            Ok(value) => Response::with_data(value),
            Err(error) => failed(HbotError::internal(format!(
                "bot_feature_default_set 序列化失败：{error}"
            ))),
        },
        Err(error) => failed(error),
    }
}

/// 删除当前 Bot 的一条功能包默认，恢复清单 `defaultEnabled`（`bot_feature_default_reset`）。
///
/// 默认不存在时幂等成功；功能包 id 必须仍存在于项目清单，否则 `-32004`。
pub async fn bot_feature_default_reset(
    state: &AppState,
    bot_id: BotId,
    feature_id: String,
) -> Response {
    let root = match state.project_root() {
        Some(root) => root,
        None => return failed(HbotError::invalid("没有打开项目：无法读取功能包清单")),
    };
    let store = Arc::clone(state.store());
    let write = {
        let feature_id = feature_id.clone();
        state
            .blocking(move || {
                let registry = hbot_code::FeatureRegistry::load(&root)
                    .map_err(|error| HbotError::invalid(format!("功能包清单非法：{error}")))?;
                if registry.get(&feature_id).is_none() {
                    return Err(HbotError::invalid(format!(
                        "项目里没有功能包 `{feature_id}`；先在 src/features/{feature_id}/feature.json 写清单"
                    )));
                }
                ensure_bot(&store, &bot_id)?;
                store
                    .delete_bot_feature_default(&bot_id, &feature_id)
                    .map_err(store_failed)
            })
            .await
    };
    if let Err(error) = write {
        return failed(error);
    }
    match feature_default_views(state, bot_id).await {
        Ok(views) => match serde_json::to_value(&views) {
            Ok(value) => Response::with_data(value),
            Err(error) => failed(HbotError::internal(format!(
                "bot_feature_default_reset 序列化失败：{error}"
            ))),
        },
        Err(error) => failed(error),
    }
}

async fn feature_views(
    state: &AppState,
    bot_id: BotId,
    conversation_id: ConversationId,
) -> Result<Vec<FeatureView>, HbotError> {
    let root = state
        .project_root()
        .ok_or_else(|| HbotError::invalid("没有打开项目：无法读取功能包清单"))?;
    let store = Arc::clone(state.store());
    state
        .blocking(move || {
            ensure_feature_target(&store, &bot_id, &conversation_id)?;
            let registry = hbot_code::FeatureRegistry::load(&root)
                .map_err(|error| HbotError::invalid(format!("功能包清单非法：{error}")))?;
            let session_rows = store
                .list_bot_features(&bot_id, &conversation_id)
                .map_err(store_failed)?;
            let default_rows = store
                .list_bot_feature_defaults(&bot_id)
                .map_err(store_failed)?;
            let overrides: std::collections::HashMap<_, _> = session_rows
                .into_iter()
                .map(|row| (row.feature_id.clone(), row))
                .collect();
            let defaults: std::collections::HashMap<_, _> = default_rows
                .into_iter()
                .map(|row| (row.feature_id.clone(), row))
                .collect();
            Ok(registry
                .features()
                .iter()
                .map(|manifest| {
                    let session = overrides.get(&manifest.id);
                    let bot = defaults.get(&manifest.id);
                    let bot_config = bot.and_then(|row| config_object(&row.config_json));
                    let bot_enabled = bot.map_or(manifest.default_enabled, |row| row.enabled);
                    let config = session
                        .and_then(|row| config_object(&row.config_json))
                        .or(bot_config)
                        .unwrap_or_else(|| serde_json::json!({}));
                    FeatureView {
                        id: manifest.id.clone(),
                        name: manifest.name.clone(),
                        description: manifest.description.clone(),
                        default_enabled: manifest.default_enabled,
                        commands: manifest.commands.clone(),
                        capabilities: manifest.capabilities.clone(),
                        bot_enabled,
                        bot_updated_at: bot.map(|row| Timestamp::from_unix_millis(row.updated_at)),
                        enabled: session.map_or(bot_enabled, |row| row.enabled),
                        config,
                        updated_at: session.map(|row| Timestamp::from_unix_millis(row.updated_at)),
                    }
                })
                .collect())
        })
        .await
}

async fn feature_default_views(
    state: &AppState,
    bot_id: BotId,
) -> Result<Vec<FeatureDefaultView>, HbotError> {
    let root = state
        .project_root()
        .ok_or_else(|| HbotError::invalid("没有打开项目：无法读取功能包清单"))?;
    let store = Arc::clone(state.store());
    state
        .blocking(move || {
            ensure_bot(&store, &bot_id)?;
            let registry = hbot_code::FeatureRegistry::load(&root)
                .map_err(|error| HbotError::invalid(format!("功能包清单非法：{error}")))?;
            let rows = store
                .list_bot_feature_defaults(&bot_id)
                .map_err(store_failed)?;
            let defaults: std::collections::HashMap<_, _> = rows
                .into_iter()
                .map(|row| (row.feature_id.clone(), row))
                .collect();
            Ok(registry
                .features()
                .iter()
                .map(|manifest| {
                    let row = defaults.get(&manifest.id);
                    let config = row
                        .and_then(|row| config_object(&row.config_json))
                        .unwrap_or_else(|| serde_json::json!({}));
                    FeatureDefaultView {
                        id: manifest.id.clone(),
                        name: manifest.name.clone(),
                        description: manifest.description.clone(),
                        default_enabled: manifest.default_enabled,
                        commands: manifest.commands.clone(),
                        capabilities: manifest.capabilities.clone(),
                        enabled: row.map_or(manifest.default_enabled, |row| row.enabled),
                        config,
                        updated_at: row.map(|row| Timestamp::from_unix_millis(row.updated_at)),
                    }
                })
                .collect())
        })
        .await
}

fn config_object(raw: &str) -> Option<serde_json::Value> {
    serde_json::from_str::<serde_json::Value>(raw)
        .ok()
        .filter(serde_json::Value::is_object)
}

fn serialize_config(label: &str, value: serde_json::Value) -> Result<String, HbotError> {
    if !value.is_object() {
        return Err(HbotError::invalid(format!(
            "{label} 必须是 JSON 对象（不是数组、字符串或 null）"
        )));
    }
    serde_json::to_string(&value)
        .map_err(|error| HbotError::internal(format!("{label} 序列化失败：{error}")))
}

fn ensure_bot(store: &hbot_store::Store, bot_id: &BotId) -> Result<(), HbotError> {
    if store.get_bot(bot_id).map_err(store_failed)?.is_none() {
        return Err(HbotError::not_found("bot", bot_id.to_string()));
    }
    Ok(())
}

fn ensure_feature_target(
    store: &hbot_store::Store,
    bot_id: &BotId,
    conversation_id: &ConversationId,
) -> Result<(), HbotError> {
    ensure_bot(store, bot_id)?;
    let conversation = store
        .get_conversation(conversation_id)
        .map_err(store_failed)?
        .ok_or_else(|| HbotError::not_found("conversation", conversation_id.to_string()))?;
    if conversation.bot_id != *bot_id {
        return Err(HbotError::invalid(format!(
            "会话 {conversation_id} 不属于 bot {bot_id}"
        )));
    }
    Ok(())
}

/// 读一个会话的真实收发历史（`inbound` + `outbound` 合并，时间升序）。
///
/// 只读账本：不注入、不重发、不改状态。`outbound` 行只证明**已入队**；是否送达看
/// `bot_runtime` 的 `outboxSent` / `outboxFailed` 与运行日志。
pub async fn bot_history(
    state: &AppState,
    bot_id: BotId,
    conversation_id: ConversationId,
    limit: usize,
) -> Response {
    let capped = u32::try_from(limit.min(MAX_VIEW_LIMIT)).unwrap_or(u32::MAX);
    let store = Arc::clone(state.store());
    let rows = state
        .blocking(move || {
            if store.get_bot(&bot_id).map_err(store_failed)?.is_none() {
                return Err(HbotError::not_found("bot", bot_id.to_string()));
            }
            let conversation = store
                .get_conversation(&conversation_id)
                .map_err(store_failed)?
                .ok_or_else(|| HbotError::not_found("conversation", conversation_id.to_string()))?;
            if conversation.bot_id != bot_id {
                // 不把别的 bot 的会话历史借给当前 bot：ID 写错时返回 not_found，
                // 而不是返回一份看起来正常、实际串号的聊天记录。
                return Err(HbotError::not_found(
                    "conversation",
                    conversation_id.to_string(),
                ));
            }
            store
                .list_history(&bot_id, &conversation_id, capped)
                .map_err(store_failed)
        })
        .await;

    let rows = match rows {
        Ok(rows) => rows,
        Err(error) => return failed(error),
    };

    let messages: Vec<BotHistoryMessage> = rows
        .into_iter()
        .map(|row| BotHistoryMessage {
            direction: row.direction,
            message_id: row.message_id,
            text: row.text,
            sender_id: row.sender_id,
            at: Timestamp::from_unix_millis(row.at),
            state: row.state,
        })
        .collect();

    match serde_json::to_value(messages) {
        Ok(value) => Response::with_data(value),
        Err(error) => failed(HbotError::internal(format!(
            "bot_history 序列化失败：{error}"
        ))),
    }
}

/// 列一个 bot 最近的作业行（**新的在前**），给作业面板用。
///
/// 只读：不派发、不改状态、不跑 handler。`bot` 必须存在 —— 对一个不存在的 bot
/// 返回空数组会让面板显示「这个 bot 什么都没跑过」，而真相是这个 id 写错了（`-32001`）。
pub async fn bot_jobs(state: &AppState, bot_id: BotId, limit: usize) -> Response {
    let capped = u32::try_from(limit.min(MAX_VIEW_LIMIT)).unwrap_or(u32::MAX);
    let store = Arc::clone(state.store());
    let rows = match state
        .blocking(move || {
            if store.get_bot(&bot_id).map_err(store_failed)?.is_none() {
                return Err(HbotError::not_found("bot", bot_id.to_string()));
            }
            store
                .list_recent_jobs_for_bot(&bot_id, capped)
                .map_err(store_failed)
        })
        .await
    {
        Ok(rows) => rows,
        Err(error) => return failed(error),
    };

    let views: Vec<JobView> = rows.into_iter().map(job_view).collect();

    match serde_json::to_value(views) {
        Ok(value) => Response::with_data(value),
        Err(error) => failed(HbotError::internal(format!("bot_jobs 序列化失败：{error}"))),
    }
}

fn job_view(row: JobRow) -> JobView {
    JobView {
        id: row.id,
        name: row.name,
        state: row.state,
        attempts: row.attempts,
        budget_ms: row.budget_ms,
        conversation: row.conversation,
        next_at: row.next_at,
        last_error: row.last_error,
        created_at: row.created_at,
    }
}

fn job_response(row: JobRow) -> Response {
    match serde_json::to_value(job_view(row)) {
        Ok(value) => Response::with_data(value),
        Err(error) => failed(HbotError::internal(format!("作业序列化失败：{error}"))),
    }
}

/// 人工重试一条 failed / cancelled 作业；`done` 不重放。
pub async fn bot_job_retry(state: &AppState, bot_id: BotId, job_id: JobId) -> Response {
    let store = Arc::clone(state.store());
    let now = state.clock().now().unix_millis();
    let changed = state
        .blocking(move || {
            if store.get_bot(&bot_id).map_err(store_failed)?.is_none() {
                return Err(HbotError::not_found("bot", bot_id.to_string()));
            }
            let changed = store
                .retry_job(&bot_id, &job_id, now)
                .map_err(store_failed)?;
            if !changed {
                return Err(retry_refusal(&store, &job_id));
            }
            store
                .get_job(&job_id)
                .map_err(store_failed)?
                .ok_or_else(|| HbotError::not_found("job", job_id.to_string()))
        })
        .await;

    match changed {
        Ok(row) => job_response(row),
        Err(error) => failed(error),
    }
}

/// 人工取消一条 pending 作业；运行中的明确拒绝，交给停 Bot。
pub async fn bot_job_cancel(state: &AppState, bot_id: BotId, job_id: JobId) -> Response {
    let store = Arc::clone(state.store());
    let now = state.clock().now().unix_millis();
    let changed = state
        .blocking(move || {
            if store.get_bot(&bot_id).map_err(store_failed)?.is_none() {
                return Err(HbotError::not_found("bot", bot_id.to_string()));
            }
            let changed = store
                .cancel_job(&bot_id, &job_id, now)
                .map_err(store_failed)?;
            if !changed {
                return Err(cancel_refusal(&store, &job_id));
            }
            store
                .get_job(&job_id)
                .map_err(store_failed)?
                .ok_or_else(|| HbotError::not_found("job", job_id.to_string()))
        })
        .await;

    match changed {
        Ok(row) => job_response(row),
        Err(error) => failed(error),
    }
}

/// 重试失败时把“为什么不行”说成人话；不在一条泛化 `conflict` 里丢掉状态。
fn retry_refusal(store: &hbot_store::Store, job_id: &JobId) -> HbotError {
    match store.get_job(job_id) {
        Ok(Some(row)) => match row.state.as_str() {
            "running" => HbotError::invalid("作业正在运行，不能重试；要停止请先停 Bot"),
            "pending" => HbotError::invalid("作业还在排队，不需要重试"),
            "done" => HbotError::invalid("已成功完成的作业不允许重放；请新建作业"),
            other => HbotError::conflict(format!("作业当前状态是 {other}，不能重试")),
        },
        Ok(None) => HbotError::not_found("job", job_id.to_string()),
        Err(error) => HbotError::internal(format!("读取作业失败：{error}")),
    }
}

/// 取消失败时同样区分“运行中”和“已经结束”。
fn cancel_refusal(store: &hbot_store::Store, job_id: &JobId) -> HbotError {
    match store.get_job(job_id) {
        Ok(Some(row)) => match row.state.as_str() {
            "running" => HbotError::invalid("作业正在运行，不能在这里取消；请先停 Bot"),
            "pending" => HbotError::conflict("作业状态已变化，请刷新后重试"),
            other => HbotError::invalid(format!("作业已经结束（{other}），不需要取消")),
        },
        Ok(None) => HbotError::not_found("job", job_id.to_string()),
        Err(error) => HbotError::internal(format!("读取作业失败：{error}")),
    }
}

/// 列一个 bot 最近的等待行（**新的在前**），等待面板用。
///
/// 与 [`bot_jobs`] 同口径：只读快照、终态行也回、bot 不存在时 `-32001`。
/// 这里**不**重发提示、也不结算超时 —— 那是 tick 的活，面板读一眼不该改任何状态。
pub async fn bot_waits(state: &AppState, bot_id: BotId, limit: usize) -> Response {
    let capped = u32::try_from(limit.min(MAX_VIEW_LIMIT)).unwrap_or(u32::MAX);
    let store = Arc::clone(state.store());
    let rows = match state
        .blocking(move || {
            if store.get_bot(&bot_id).map_err(store_failed)?.is_none() {
                return Err(HbotError::not_found("bot", bot_id.to_string()));
            }
            store
                .list_recent_waits_for_bot(&bot_id, capped)
                .map_err(store_failed)
        })
        .await
    {
        Ok(rows) => rows,
        Err(error) => return failed(error),
    };

    let views: Vec<WaitView> = rows
        .into_iter()
        .map(|row| WaitView {
            id: row.id,
            key: row.key,
            prompt: row.prompt,
            scope: row.scope,
            state: row.state,
            conversation: row.conversation,
            deadline: row.deadline,
            reminders_left: row.reminders_left,
            timeout_ms: row.timeout_ms,
            created_at: row.created_at,
        })
        .collect();

    match serde_json::to_value(views) {
        Ok(value) => Response::with_data(value),
        Err(error) => failed(HbotError::internal(format!(
            "bot_waits 序列化失败：{error}"
        ))),
    }
}

/// `bot_kv` 里 `ticket:` 前缀的一条 JSON；只用于把模板的数据转成 [`TicketView`]。
///
/// chat / workflow 写 camelCase 长字段，support / voice 写 `sender` + `at` 短字段；
/// 两种都收，缺 `text` 时用 `reason` 兜底，缺会话字段时用键名的 `ticket:` 后缀兜底。
///
/// 解析失败的行直接跳过：面板不该因为一条旧格式数据整块变红；跳过也不改库。
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct TicketRecord {
    id: String,
    conversation_id: Option<String>,
    #[serde(alias = "sender")]
    sender_id: Option<String>,
    text: Option<String>,
    reason: String,
    status: String,
    #[serde(alias = "at")]
    created_at: Option<i64>,
}

/// 列一个 bot 的人工工单（`bot_kv` 的 `ticket:` 前缀，**新的在前**）。
///
/// 只读快照：不关闭工单、不改人工状态。工单不是核心表，模板换实现后这里仍
/// 按前缀读；因此 `limit` 截断、坏 JSON 跳过，剩余不足 `limit` 不视为错误。
pub async fn bot_tickets(state: &AppState, bot_id: BotId, limit: usize) -> Response {
    let limit = limit.min(MAX_VIEW_LIMIT);
    let store = Arc::clone(state.store());
    let now = state.clock().now().unix_millis();
    let views = match state
        .blocking(move || {
            if store.get_bot(&bot_id).map_err(store_failed)?.is_none() {
                return Err(HbotError::not_found("bot", bot_id.to_string()));
            }
            let keys = store
                .list_kv(&bot_id, Some("ticket:"), u32::MAX, now)
                .map_err(store_failed)?;
            let mut out = Vec::new();
            for key in keys {
                let Some(text) = store.get_kv(&bot_id, &key, now).map_err(store_failed)? else {
                    continue;
                };
                let Ok(record) = serde_json::from_str::<TicketRecord>(&text) else {
                    continue;
                };
                if record.id.trim().is_empty() {
                    continue;
                }
                let conversation = key.strip_prefix("ticket:").unwrap_or("");
                out.push(ticket_view(record, conversation));
            }
            out.sort_by_key(|ticket| std::cmp::Reverse(ticket.created_at));
            // `list_kv` 的 limit 是按 key 截断，不能保证留下最新工单；所以先读全量
            // 再按 createdAt 排序，最后才按面板上限截断。
            out.truncate(limit);
            Ok(out)
        })
        .await
    {
        Ok(views) => views,
        Err(error) => return failed(error),
    };

    match serde_json::to_value(views) {
        Ok(value) => Response::with_data(value),
        Err(error) => failed(HbotError::internal(format!(
            "bot_tickets 序列化失败：{error}"
        ))),
    }
}

fn non_empty(value: Option<String>) -> Option<String> {
    value.filter(|item| !item.trim().is_empty())
}

fn ticket_view(record: TicketRecord, fallback_conversation: &str) -> TicketView {
    let text = non_empty(record.text).unwrap_or_else(|| record.reason.clone());
    TicketView {
        id: record.id,
        conversation_id: non_empty(record.conversation_id)
            .or_else(|| non_empty(Some(fallback_conversation.to_owned()))),
        sender_id: non_empty(record.sender_id),
        text,
        reason: record.reason,
        status: record.status,
        created_at: record.created_at,
    }
}

fn is_ticket_status(value: &str) -> bool {
    matches!(value, "open" | "closed" | "cancelled")
}

/// 旧状态还接受 `claimed`：模板里的 `/认领工单` 会写它，运营面板要能把处理中
/// 的工单重新打开，而不是因为旧状态不在目标集合里拒绝所有动作。
fn is_ticket_current_status(value: &str) -> bool {
    matches!(value, "open" | "closed" | "cancelled" | "claimed")
}

fn ticket_conversation_id(value: &serde_json::Value, key: &str) -> Option<String> {
    non_empty(
        value
            .get("conversationId")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned),
    )
    .or_else(|| non_empty(Some(key.strip_prefix("ticket:").unwrap_or("").to_owned())))
}

const TICKET_LINK_TTL_MS: i64 = 7 * 24 * 60 * 60 * 1000;
const REQUEST_LINK_TTL_MS: i64 = 30 * 24 * 60 * 60 * 1000;

/// 工单状态变更后，把模板约定的联动键一起收口。
///
/// - `handoff:<conversationId>`：结束 / 撤销时删掉，让 Bot 恢复自动回复；重新打开时
///   补回，避免人还在处理、Bot 却开始抢答。
/// - `tickets:<conversationId>`：support / voice 的会话内台账；只改同 id 行的
///   `status`，`cancelled` 映射成模板认识的 `closed`，不洗掉备注、处理人等字段。
/// - `request:<ticketId>`：workflow 的办理单；closed / cancelled 同步到同一状态，
///   重新打开回 `pending`，避免面板关了单、聊天里 `/状态` 还显示待处理。
///
/// 这些都是模板写法的联动，不是核心表；读不到或不是约定形状就跳过，不让一条旧数据
/// 阻止工单本身的状态写入。
fn sync_ticket_links(
    store: &hbot_store::Store,
    bot_id: &BotId,
    conversation: Option<&str>,
    ticket_id: &str,
    status: &str,
    now: i64,
) -> Result<(), HbotError> {
    if let Some(conversation) = conversation {
        let handoff_key = format!("handoff:{conversation}");
        if status == "open" {
            // chat 模板记 `ticketId`，support 模板记 `id`；两个都写，重开时不挑模板形状。
            let handoff = serde_json::json!({ "id": ticket_id, "ticketId": ticket_id, "at": now });
            let text = serde_json::to_string(&handoff)
                .map_err(|error| HbotError::internal(format!("人工状态序列化失败：{error}")))?;
            store
                .set_kv(
                    bot_id,
                    &handoff_key,
                    &text,
                    Some(now.saturating_add(TICKET_LINK_TTL_MS)),
                    now,
                )
                .map_err(store_failed)?;
        } else {
            store
                .delete_kv(bot_id, &handoff_key)
                .map_err(store_failed)?;
        }

        let ledger_key = format!("tickets:{conversation}");
        if let Some(text) = store
            .get_kv(bot_id, &ledger_key, now)
            .map_err(store_failed)?
            && let Ok(mut ledger) = serde_json::from_str::<serde_json::Value>(&text)
        {
            let linked_status = match status {
                "open" => Some("open"),
                "closed" | "cancelled" => Some("closed"),
                _ => None,
            };
            if let (Some(rows), Some(linked_status)) = (ledger.as_array_mut(), linked_status) {
                let mut changed = false;
                for row in rows.iter_mut() {
                    if row.get("id").and_then(serde_json::Value::as_str) != Some(ticket_id) {
                        continue;
                    }
                    let Some(object) = row.as_object_mut() else {
                        continue;
                    };
                    object.insert(
                        "status".to_owned(),
                        serde_json::Value::String(linked_status.to_owned()),
                    );
                    if linked_status == "open" {
                        // 重开是回到“待认领”，上一次的认领人与结单时刻不该继续留着。
                        object.remove("owner");
                        object.remove("closedAt");
                    }
                    changed = true;
                }
                if changed {
                    let text = serde_json::to_string(&ledger).map_err(|error| {
                        HbotError::internal(format!("工单台账序列化失败：{error}"))
                    })?;
                    store
                        .set_kv(
                            bot_id,
                            &ledger_key,
                            &text,
                            Some(now.saturating_add(TICKET_LINK_TTL_MS)),
                            now,
                        )
                        .map_err(store_failed)?;
                }
            }
        }
    }

    let request_key = format!("request:{ticket_id}");
    if let Some(text) = store
        .get_kv(bot_id, &request_key, now)
        .map_err(store_failed)?
        && let Ok(mut request) = serde_json::from_str::<serde_json::Value>(&text)
    {
        let matches_ticket = request
            .get("id")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|id| id == ticket_id);
        if matches_ticket && let Some(object) = request.as_object_mut() {
            let request_status = match status {
                "open" => Some("pending"),
                "closed" => Some("closed"),
                "cancelled" => Some("cancelled"),
                _ => None,
            };
            if let Some(request_status) = request_status {
                object.insert(
                    "status".to_owned(),
                    serde_json::Value::String(request_status.to_owned()),
                );
                match status {
                    "open" => {
                        object.remove("closedAt");
                        object.remove("cancelledAt");
                    }
                    "closed" => {
                        object.remove("cancelledAt");
                        object.insert("closedAt".to_owned(), serde_json::json!(now));
                    }
                    "cancelled" => {
                        object.remove("closedAt");
                        object.insert("cancelledAt".to_owned(), serde_json::json!(now));
                    }
                    _ => {}
                }
                let text = serde_json::to_string(&request)
                    .map_err(|error| HbotError::internal(format!("办理单序列化失败：{error}")))?;
                store
                    .set_kv(
                        bot_id,
                        &request_key,
                        &text,
                        Some(now.saturating_add(REQUEST_LINK_TTL_MS)),
                        now,
                    )
                    .map_err(store_failed)?;
            }
        }
    }

    Ok(())
}

/// 改一条 `ticket:` KV 记录的状态，保留模板写入的其余字段与 TTL。
///
/// 工单不是核心表，所以这里只动约定字段 `status`；`expectedStatus` 是乐观并发闸，
/// 两个运营同时点“结束”时后手会收到冲突，而不是把先手刚做的处理悄悄盖掉。
pub async fn bot_ticket_set_status(
    state: &AppState,
    bot_id: BotId,
    ticket_id: String,
    status: String,
    expected_status: String,
) -> Response {
    let ticket_id = ticket_id.trim().to_owned();
    if ticket_id.is_empty() || ticket_id.len() > 128 {
        return failed(HbotError::invalid(
            "bot_ticket_set_status: ticketId 不能为空且最长 128",
        ));
    }
    let status = status.trim().to_owned();
    let expected_status = expected_status.trim().to_owned();
    if !is_ticket_status(&status) || !is_ticket_current_status(&expected_status) {
        return failed(HbotError::invalid(
            "bot_ticket_set_status: status 只接受 open、closed、cancelled；expectedStatus 还接受 claimed",
        ));
    }
    if status == expected_status {
        return failed(HbotError::invalid(
            "bot_ticket_set_status: 新状态与旧状态相同",
        ));
    }

    let store = Arc::clone(state.store());
    let now = state.clock().now().unix_millis();
    let updated = state
        .blocking(move || {
            if store.get_bot(&bot_id).map_err(store_failed)?.is_none() {
                return Err(HbotError::not_found("bot", bot_id.to_string()));
            }
            let rows = store
                .list_kv_rows(&bot_id, Some("ticket:"), u32::MAX, now)
                .map_err(store_failed)?;
            let mut matched: Option<(String, Option<i64>, serde_json::Value)> = None;
            for row in rows {
                let Ok(value) = serde_json::from_str::<serde_json::Value>(&row.value_json) else {
                    continue;
                };
                let Some(id) = value.get("id").and_then(serde_json::Value::as_str) else {
                    continue;
                };
                if id != ticket_id {
                    continue;
                }
                if matched.is_some() {
                    return Err(HbotError::conflict(format!(
                        "工单 {ticket_id} 在 KV 里命中多条记录，拒绝盲改"
                    )));
                }
                matched = Some((row.key, row.expires_at, value));
            }
            let Some((key, expires_at, mut value)) = matched else {
                return Err(HbotError::not_found("ticket", ticket_id));
            };
            let conversation = ticket_conversation_id(&value, &key);
            let current = value
                .get("status")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            if current != expected_status {
                return Err(HbotError::conflict(format!(
                    "工单状态已经变成 {current}，请刷新后再操作"
                )));
            }
            let Some(object) = value.as_object_mut() else {
                return Err(HbotError::invalid("工单记录不是 JSON 对象"));
            };
            object.insert(
                "status".to_owned(),
                serde_json::Value::String(status.clone()),
            );
            let text = serde_json::to_string(&value)
                .map_err(|error| HbotError::internal(format!("工单序列化失败：{error}")))?;
            store
                .set_kv(&bot_id, &key, &text, expires_at, now)
                .map_err(store_failed)?;
            sync_ticket_links(
                &store,
                &bot_id,
                conversation.as_deref(),
                &ticket_id,
                &status,
                now,
            )?;
            let record = serde_json::from_value::<TicketRecord>(value)
                .map_err(|error| HbotError::internal(format!("工单回读失败：{error}")))?;
            Ok(ticket_view(
                record,
                conversation.as_deref().unwrap_or_default(),
            ))
        })
        .await;

    match updated {
        Ok(ticket) => match serde_json::to_value(ticket) {
            Ok(value) => Response::with_data(value),
            Err(error) => failed(HbotError::internal(format!(
                "bot_ticket_set_status 序列化失败：{error}"
            ))),
        },
        Err(error) => failed(error),
    }
}

/// 清理一个玩家明确列出的 `rpg:session:` 键；玩家档案不动。
///
/// 只接受带完整前缀且以 `:<senderId>` 结尾的键，避免这条命令变成任意 KV 删除；
/// 重复键按一次算，已经消失的键不报错（幂等）。
pub async fn bot_player_clear_sessions(
    state: &AppState,
    bot_id: BotId,
    sender_id: String,
    keys: Vec<String>,
) -> Response {
    let sender_id = sender_id.trim().to_owned();
    if sender_id.is_empty() || sender_id.len() > 256 {
        return failed(HbotError::invalid(
            "bot_player_clear_sessions: senderId 不能为空且最长 256",
        ));
    }
    if keys.is_empty() || keys.len() > 128 {
        return failed(HbotError::invalid(
            "bot_player_clear_sessions: keys 必须为 1..=128 条",
        ));
    }
    let suffix = format!(":{sender_id}");
    let mut unique = std::collections::BTreeSet::new();
    for key in keys {
        let key = key.trim();
        if !key.starts_with("rpg:session:") || !key.ends_with(&suffix) || key.len() > 512 {
            return failed(HbotError::invalid(format!(
                "bot_player_clear_sessions: 不是该玩家的 rpg:session 键（{key}）"
            )));
        }
        unique.insert(key.to_owned());
    }

    let store = Arc::clone(state.store());
    let cleared = state
        .blocking(move || {
            if store.get_bot(&bot_id).map_err(store_failed)?.is_none() {
                return Err(HbotError::not_found("bot", bot_id.to_string()));
            }
            let mut cleared = 0usize;
            for key in unique {
                if store.delete_kv(&bot_id, &key).map_err(store_failed)? {
                    cleared += 1;
                }
            }
            Ok(cleared)
        })
        .await;

    match cleared {
        Ok(cleared) => match serde_json::to_value(BotPlayerClearResult { cleared }) {
            Ok(value) => Response::with_data(value),
            Err(error) => failed(HbotError::internal(format!(
                "bot_player_clear_sessions 序列化失败：{error}"
            ))),
        },
        Err(error) => failed(error),
    }
}

/// 读当前 Bot 的一段 KV 快照（按前缀，只读）。
///
/// 与 [`bot_tickets`] 同一条读路径，但不解析值的业务语义：RPG 玩家档案、运营面板
/// 都从 `bot_kv` 的约定前缀取数。前缀必须非空，避免一条命令把整个 Bot 的键值拖出来；
/// 超过 [`MAX_BOT_KV_LIMIT`] 按上限截断并返回 `truncated = true`，不报错。
pub async fn bot_kv_list(
    state: &AppState,
    bot_id: BotId,
    prefix: String,
    limit: usize,
) -> Response {
    let prefix = prefix.trim().to_owned();
    if prefix.is_empty() {
        return failed(HbotError::invalid("bot_kv_list: prefix 不能为空"));
    }
    if limit == 0 {
        return failed(HbotError::invalid("bot_kv_list: limit 必须大于 0"));
    }
    let limit = limit.min(MAX_BOT_KV_LIMIT);
    let store = Arc::clone(state.store());
    let now = state.clock().now().unix_millis();
    let snapshot = match state
        .blocking(move || {
            if store.get_bot(&bot_id).map_err(store_failed)?.is_none() {
                return Err(HbotError::not_found("bot", bot_id.to_string()));
            }
            // 多取一条只用于判断“后面还有没有”，不把多出来的行交给 UI。
            let rows = store
                .list_kv_rows(&bot_id, Some(&prefix), (limit + 1) as u32, now)
                .map_err(store_failed)?;
            let truncated = rows.len() > limit;
            let entries = rows
                .into_iter()
                .take(limit)
                .map(|row| BotKvEntryView {
                    key: row.key,
                    value_json: row.value_json,
                    updated_at: row.updated_at,
                    expires_at: row.expires_at,
                })
                .collect();
            Ok(BotKvSnapshotView { entries, truncated })
        })
        .await
    {
        Ok(snapshot) => snapshot,
        Err(error) => return failed(error),
    };

    match serde_json::to_value(snapshot) {
        Ok(value) => Response::with_data(value),
        Err(error) => failed(HbotError::internal(format!(
            "bot_kv_list 序列化失败：{error}"
        ))),
    }
}

/// `bots.status` 列（TEXT）→ DTO 的 [`BotStatus`]，先看本进程活跃态。
///
/// `degraded` 有对应档；`running` / `error` / `stopped` 在没有 supervisor 时一律
/// `stopped`——DTO 的 `BotStatus` 没有 `Error`（见模块文档），失败原因走
/// `bot.status` 事件的 `error` 字段与日志，不塞进状态枚举。
pub(super) fn live_status(state: &AppState, bot_id: BotId, persisted: Option<&str>) -> BotStatus {
    if state.bots().is_running(&bot_id) {
        return BotStatus::Running;
    }
    if state.bots().is_reserved(&bot_id) {
        return BotStatus::Starting;
    }
    match persisted {
        Some(BOT_STATUS_DEGRADED) => BotStatus::Degraded,
        Some("stopped") | None => BotStatus::Stopped,
        Some(other) => {
            tracing::debug!(
                bot = %bot_id,
                status = other,
                "库里这份状态没有对应的活跃 supervisor，按 stopped 返回"
            );
            BotStatus::Stopped
        }
    }
}

/// `logs.level` 列（TEXT）→ DTO 的 [`LogLevel`]；未知值按 info 处理并留痕。
pub(super) fn log_level(raw: &str) -> LogLevel {
    match raw {
        "trace" => LogLevel::Trace,
        "debug" => LogLevel::Debug,
        "warn" => LogLevel::Warn,
        "error" => LogLevel::Error,
        "info" => LogLevel::Info,
        other => {
            tracing::debug!(level = other, "日志行的 level 不在枚举内，按 info 返回");
            LogLevel::Info
        }
    }
}
