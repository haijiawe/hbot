use std::path::Path;
use std::time::Duration;

use hbot_code::Limits;
use hbot_core::{BotId, HbotError};

use crate::app::runtime::{
    custom, dingtalk, discord, feishu, local, onebot, platform_list, qq, telegram, webhook_adapter,
    wecom,
};

use super::schema::{BotEntry, BotsFile, bots_known_fields};
use super::warnings::deserialize_with_warnings;
use super::{BotConfig, bots_file, file_label};

/// 从项目根的 `bots.json` 读出某个 bot 的配置。
///
/// 失败一律是 [`HbotError::invalid`]（wire 码 -32002）：这是**用户配置**问题，
/// 消息里必须带上文件路径、bot id 和可照抄的 schema，否则用户只能猜。
///
/// 字段按 `platform` **必填校验**（缺哪个点哪个名，不许退化成空串去连）：
///
/// * `onebot11`（含不写 `platform`）— 必须有非空 `url`；
/// * `qq_official` — 必须有 `appId` 与 `clientSecret`；
/// * 其它值 — 直接报错并列出允许值。
///
/// # Errors
///
/// 文件不存在、JSON 不合法、没有该 bot 的条目、缺该平台必填的字段、`platform` 不认识
/// —— 都是 -32002。
pub fn read_bot_config(root: &Path, bot_id: &BotId) -> Result<BotConfig, HbotError> {
    let path = bots_file(root);
    let raw = std::fs::read_to_string(&path).map_err(|error| {
        HbotError::invalid(format!(
            "bot {bot_id} 没有可用配置：读不到 {}（{error}）。在项目根建 bots.json，\
             格式见 docs/02-architecture.md 与 crates/hbot-rpc/src/app/runtime/config/：\
             {{\"bots\":[{{\"id\":\"{bot_id}\",\"url\":\"ws://127.0.0.1:3001\"}}]}}（OneBot 11）\
             或 {{\"bots\":[{{\"id\":\"{bot_id}\",\"platform\":\"qq_official\",\
             \"appId\":\"...\",\"clientSecret\":\"...\"}}]}}（QQ 官方机器人）",
            file_label(&path)
        ))
    })?;

    // 未知字段只**告警**、不失败（`deserialize_with_warnings` 的文档写了为什么不用
    // `deny_unknown_fields`）；字段类型错、缺必填、JSON 语法错仍然是 -32002。
    let parsed: BotsFile =
        deserialize_with_warnings(&path, &raw, bots_known_fields).map_err(|error| {
            HbotError::invalid(format!(
                "bot {bot_id} 的配置无法解析：{} 不是合法的 bots.json（{error}）",
                file_label(&path)
            ))
        })?;

    let entry = parsed
        .bots
        .into_iter()
        .find(|entry| entry.id.trim() == bot_id.to_string())
        .ok_or_else(|| {
            HbotError::invalid(format!(
                "bot {bot_id} 没有可用配置：{} 里没有 id 等于 {bot_id} 的条目",
                file_label(&path)
            ))
        })?;

    let BotEntry {
        id: _,
        url,
        token,
        app_id,
        client_secret,
        self_id,
        port,
        agent_id,
        encrypt_key,
        api_base,
        custom_bot,
        name,
        platform,
        limits: limits_entry,
        profile: _,
    } = entry;

    // `platform` 的"没写 = onebot11"只在 `effective_platform` 判定一次。
    let platform = trimmed(platform);
    let effective = platform.as_deref().unwrap_or(onebot::PLATFORM).to_owned();
    let ws_url = match effective.as_str() {
        onebot::PLATFORM => Some(require_onebot_url(&path, bot_id, url)?),
        qq::PLATFORM => {
            // QQ 官方不用 ws:// 地址（网关靠 access token 换），填了也不参与连接。
            // 这里**不**把空串塞进 ws_url：空串的语义是"连一个空地址"，会被误解。
            None
        }
        local::PLATFORM => {
            // 本地试跑不连任何端点，所以 url 既不校验也不保留：
            // 填了一个 url 也不会被使用（这一点写进了模块文档，避免有人以为它真去连）。
            None
        }
        webhook_adapter::PLATFORM => {
            // `url` 对 webhook 是出站 callback 地址（不是 WS 地址）：给了就保留，
            // 没给就只做入站监听。空串与"没写"同义。
            trimmed(url)
        }
        telegram::PLATFORM
        | feishu::PLATFORM
        | wecom::PLATFORM
        | dingtalk::PLATFORM
        | discord::PLATFORM => {
            // 这五个平台不需要用户提供 `url`：端点/监听端口由 `port` / `apiBase` 决定。
            None
        }
        custom::PLATFORM => {
            // 自定义 Bot 由项目内清单启动，没有平台 URL。
            None
        }
        other => {
            return Err(HbotError::invalid(format!(
                "bot {bot_id} 没有可用配置：{} 里该条目的 platform = `{other}` 不认识；\
                 允许的取值是 {}（不写这个字段等价于 `{}`）",
                file_label(&path),
                platform_list(),
                onebot::PLATFORM
            )));
        }
    };

    let app_id = trimmed(app_id);
    let client_secret = trimmed(client_secret);
    let custom_bot = trimmed(custom_bot);
    if effective == custom::PLATFORM && custom_bot.is_none() {
        return Err(HbotError::invalid(format!(
            "bot {bot_id} 没有可用配置：{} 里该条目缺 customBot（platform = `{}` 时必须给 \
             自定义 Bot 清单 id，指向 `.hbot/custom-bots/<id>/bot.json`）",
            file_label(&path),
            custom::PLATFORM
        )));
    }
    if effective == qq::PLATFORM {
        if app_id.is_none() {
            return Err(HbotError::invalid(format!(
                "bot {bot_id} 没有可用配置：{} 里该条目缺 appId（platform = `{}` 时必须同时给 \
                 appId 与 clientSecret：QQ 开放平台机器人后台的 AppID / AppSecret）",
                file_label(&path),
                qq::PLATFORM
            )));
        }
        if client_secret.is_none() {
            return Err(HbotError::invalid(format!(
                "bot {bot_id} 没有可用配置：{} 里该条目缺 clientSecret（platform = `{}` 时 \
                 appId 与 clientSecret 都是必填；clientSecret 就是 QQ 开放平台机器人后台的 \
                 AppSecret，只在后台重置时显示）",
                file_label(&path),
                qq::PLATFORM
            )));
        }
    }

    let limits = match limits_entry {
        None => Limits::default(),
        Some(limits) => {
            let mut base = Limits::default();
            if let Some(megabytes) = limits.memory_mb {
                // 0 不是"无限制"，是一个会让 isolate 立刻 OOM 的配置；夹到 1 MiB。
                let bytes = usize::try_from(megabytes)
                    .unwrap_or(usize::MAX)
                    .saturating_mul(1024 * 1024)
                    .max(1024 * 1024);
                base = base.with_memory_bytes(bytes);
            }
            if let Some(millis) = limits.handler_timeout_ms {
                let millis = millis.max(1);
                base = base.with_handler_timeout(Duration::from_millis(millis));
            }
            if let Some(millis) = limits.job_budget_ms {
                // 0 在这里是「不限」，由 Limits::job_budget_ms() 解释；不在这里夹取，
                // 否则「写 0 表示不限」会在解析层就被悄悄改成 1 秒。
                base = base.with_job_budget_ms(millis);
            }
            base
        }
    };

    Ok(BotConfig {
        ws_url,
        access_token: trimmed(token),
        app_id,
        client_secret,
        self_id,
        port,
        agent_id: trimmed(agent_id),
        encrypt_key: trimmed(encrypt_key),
        api_base: trimmed(api_base),
        custom_bot,
        name: trimmed(name),
        platform,
        limits,
    })
}

/// OneBot 11 的 `url`：必填，且空串与"没写"分开报（用户能一眼看出是哪种）。
fn require_onebot_url(
    path: &Path,
    bot_id: &BotId,
    url: Option<String>,
) -> Result<String, HbotError> {
    match url {
        Some(raw) if !raw.trim().is_empty() => Ok(raw.trim().to_owned()),
        Some(_) => Err(HbotError::invalid(format!(
            "bot {bot_id} 没有可用配置：{} 里该条目的 url 为空（platform = `{}` 时必须给 \
             OneBot 11 正向 WebSocket 地址，如 \"ws://127.0.0.1:3001\"）",
            file_label(path),
            onebot::PLATFORM
        ))),
        None => Err(HbotError::invalid(format!(
            "bot {bot_id} 没有可用配置：{} 里该条目缺 url（platform = `{}` 时必须给 \
             OneBot 11 正向 WebSocket 地址，如 \"ws://127.0.0.1:3001\"）",
            file_label(path),
            onebot::PLATFORM
        ))),
    }
}

/// 去掉首尾空白；空串当成"没给"（与 `read_bot_config` 的历史口径一致）。
fn trimmed(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}
