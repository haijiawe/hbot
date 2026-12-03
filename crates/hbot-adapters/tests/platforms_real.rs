//! 六平台真实凭据冒烟（默认 `#[ignore]`，只有显式给环境变量才跑）。
//!
//! 这些用例**不替代**各平台的 loopback 协议测试：loopback 证明协议形状，真实凭据
//! 只证明“这套 token / appId / secret 在当前网络下能换到平台身份”。没有凭据时
//! 直接跳过并打印缺哪个环境变量，绝不回显任何密钥值。
//!
//! ```powershell
//! $env:HBOT_REAL_TELEGRAM_TOKEN = '<bot token>'
//! $env:HBOT_REAL_FEISHU_APP_ID = 'cli_xxx'
//! $env:HBOT_REAL_FEISHU_APP_SECRET = '<secret>'
//! $env:HBOT_REAL_WECOM_CORP_ID = 'ww...'
//! $env:HBOT_REAL_WECOM_SECRET = '<secret>'
//! $env:HBOT_REAL_DINGTALK_CLIENT_ID = '<client id>'
//! $env:HBOT_REAL_DINGTALK_CLIENT_SECRET = '<secret>'
//! $env:HBOT_REAL_DISCORD_TOKEN = '<bot token>'
//! $env:HBOT_REAL_WEBHOOK_URL = 'https://example.com/hbot'
//! $env:HBOT_REAL_WEBHOOK_SECRET = '<secret>'
//! cargo test -p hbot-adapters --test platforms_real -- --ignored --nocapture
//! ```

use std::env;
use std::time::Duration;

use hbot_adapters::http::{FetchOptions, http_request_full_with};
use serde_json::{Value, json};

const TIMEOUT: Duration = Duration::from_secs(15);
const MAX_BYTES: usize = 1024 * 1024;
const FEISHU_API_BASE: &str = "https://open.feishu.cn";
const DISCORD_API_BASE: &str = "https://discord.com/api/v10";

fn required(name: &str) -> Option<String> {
    match env::var(name) {
        Ok(value) if !value.trim().is_empty() => Some(value),
        _ => {
            println!("skipping: missing {name}");
            None
        }
    }
}

fn flag(name: &str) -> bool {
    matches!(env::var(name).ok().as_deref(), Some("1" | "true" | "TRUE"))
}

/// 真实群管会改测试群状态，必须显式打开这个开关；默认 `#[ignore]` 之外再加一道闸。
fn group_smoke_enabled() -> bool {
    if flag("HBOT_REAL_GROUP_SMOKE") {
        true
    } else {
        println!("skipping: 设置 HBOT_REAL_GROUP_SMOKE=1 才会动真实群；这句话不读取任何密钥");
        false
    }
}

async fn request_with_status(
    url: &str,
    method: &str,
    body: Option<&Value>,
    headers: Vec<(String, String)>,
) -> Result<(u16, Value), String> {
    let body = body.map(|value| value.to_string());
    let options = FetchOptions {
        headers,
        ..FetchOptions::default()
    };
    let response = http_request_full_with(
        url,
        method,
        body.as_deref().map(str::as_bytes),
        body.as_ref().map(|_| "application/json"),
        TIMEOUT,
        MAX_BYTES,
        &options,
    )
    .await
    .map_err(|error| error.to_string())?;
    let status = response.status;
    // Discord 的 DELETE 成功是 204 + 空 body；这里不能把“没有 JSON”当成失败。
    if response.body.is_empty() {
        return Ok((status, Value::Null));
    }
    let value: Value = serde_json::from_slice(&response.body)
        .map_err(|error| format!("非 JSON 响应（HTTP {status}）：{error}"))?;
    Ok((status, value))
}

async fn request(
    url: &str,
    method: &str,
    body: Option<&Value>,
    headers: Vec<(String, String)>,
) -> Result<Value, String> {
    request_with_status(url, method, body, headers)
        .await
        .map(|(_, value)| value)
}

async fn feishu_tenant_token(app_id: &str, app_secret: &str) -> String {
    let value = request(
        &format!("{FEISHU_API_BASE}/open-apis/auth/v3/tenant_access_token/internal"),
        "POST",
        Some(&json!({"app_id": app_id, "app_secret": app_secret})),
        Vec::new(),
    )
    .await
    .expect("飞书 tenant token 必须能拿到 JSON");
    assert_eq!(value["code"], 0, "飞书 token 接口返回非 0 code");
    value["tenant_access_token"]
        .as_str()
        .expect("tenant_access_token 必须是字符串")
        .to_owned()
}

async fn feishu_api(
    token: &str,
    action: &str,
    method: &str,
    path: &str,
    body: Option<&Value>,
) -> Value {
    let value = request(
        &format!("{FEISHU_API_BASE}{path}"),
        method,
        body,
        vec![("Authorization".to_owned(), format!("Bearer {token}"))],
    )
    .await
    .unwrap_or_else(|error| panic!("{action} 请求失败：{error}"));
    assert_eq!(
        value["code"], 0,
        "{action} 失败：code={} msg={}",
        value["code"], value["msg"]
    );
    value
}

async fn discord_api(
    token: &str,
    action: &str,
    method: &str,
    path: &str,
    body: Option<&Value>,
) -> Value {
    let (status, value) = request_with_status(
        &format!("{DISCORD_API_BASE}{path}"),
        method,
        body,
        vec![("Authorization".to_owned(), format!("Bot {token}"))],
    )
    .await
    .unwrap_or_else(|error| panic!("{action} 请求失败：{error}"));
    assert!(
        (200..300).contains(&status),
        "{action} 返回 HTTP {status}：{value}"
    );
    value
}

/// 只给真实群管测试用；与适配器里的 `rfc3339_after` 同口径，避免测试依赖私有函数。
fn rfc3339_after(seconds: u32) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default();
    let target = now.saturating_add(u64::from(seconds));
    let days = target / 86_400;
    let day_seconds = target % 86_400;
    let (year, month, day) = civil_from_days(days as i64);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.000000+00:00",
        day_seconds / 3_600,
        (day_seconds % 3_600) / 60,
        day_seconds % 60
    )
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = (z - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_part = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_part + 2) / 5 + 1;
    let month = if month_part < 10 {
        month_part + 3
    } else {
        month_part - 9
    };
    let year = if month <= 2 { year + 1 } else { year };
    (year, month as u32, day as u32)
}

#[tokio::test]
#[ignore = "需要 HBOT_REAL_TELEGRAM_TOKEN"]
async fn telegram_bot_token_is_accepted_by_get_me() {
    let Some(token) = required("HBOT_REAL_TELEGRAM_TOKEN") else {
        return;
    };
    let url = format!("https://api.telegram.org/bot{token}/getMe");
    let value = request(&url, "GET", None, Vec::new())
        .await
        .expect("getMe 必须能拿到 JSON");
    assert_eq!(value["ok"], true, "Telegram getMe 返回 ok=false");
    assert!(
        value["result"]["is_bot"].as_bool().unwrap_or(false),
        "getMe 必须返回机器人身份"
    );
    println!("telegram getMe passed: id={}", value["result"]["id"]);
}

#[tokio::test]
#[ignore = "需要 HBOT_REAL_FEISHU_APP_ID / HBOT_REAL_FEISHU_APP_SECRET"]
async fn feishu_app_credentials_exchange_a_tenant_token() {
    let (Some(app_id), Some(app_secret)) = (
        required("HBOT_REAL_FEISHU_APP_ID"),
        required("HBOT_REAL_FEISHU_APP_SECRET"),
    ) else {
        return;
    };
    let value = request(
        "https://open.feishu.cn/open-apis/auth/v3/tenant_access_token/internal",
        "POST",
        Some(&json!({"app_id": app_id, "app_secret": app_secret})),
        Vec::new(),
    )
    .await
    .expect("飞书 tenant token 必须能拿到 JSON");
    assert_eq!(value["code"], 0, "飞书 token 接口返回非 0 code");
    let token = value["tenant_access_token"]
        .as_str()
        .expect("tenant_access_token 必须是字符串");
    assert!(!token.is_empty(), "tenant_access_token 不能为空");
    println!("feishu tenant token passed: length={}", token.len());
}

#[tokio::test]
#[ignore = "需要 HBOT_REAL_WECOM_CORP_ID / HBOT_REAL_WECOM_SECRET"]
async fn wecom_corp_credentials_exchange_an_access_token() {
    let (Some(corp_id), Some(secret)) = (
        required("HBOT_REAL_WECOM_CORP_ID"),
        required("HBOT_REAL_WECOM_SECRET"),
    ) else {
        return;
    };
    let url = format!(
        "https://qyapi.weixin.qq.com/cgi-bin/gettoken?corpid={corp_id}&corpsecret={secret}"
    );
    let value = request(&url, "GET", None, Vec::new())
        .await
        .expect("企业微信 gettoken 必须能拿到 JSON");
    assert_eq!(value["errcode"], 0, "企业微信 token 接口返回非 0 errcode");
    let token = value["access_token"]
        .as_str()
        .expect("access_token 必须是字符串");
    assert!(!token.is_empty(), "access_token 不能为空");
    println!("wecom access token passed: length={}", token.len());
}

#[tokio::test]
#[ignore = "需要 HBOT_REAL_DINGTALK_CLIENT_ID / HBOT_REAL_DINGTALK_CLIENT_SECRET"]
async fn dingtalk_client_credentials_exchange_an_access_token() {
    let (Some(client_id), Some(client_secret)) = (
        required("HBOT_REAL_DINGTALK_CLIENT_ID"),
        required("HBOT_REAL_DINGTALK_CLIENT_SECRET"),
    ) else {
        return;
    };
    let value = request(
        "https://api.dingtalk.com/v1.0/oauth2/accessToken",
        "POST",
        Some(&json!({"appKey": client_id, "appSecret": client_secret})),
        Vec::new(),
    )
    .await
    .expect("钉钉 accessToken 必须能拿到 JSON");
    let token = value["accessToken"]
        .as_str()
        .expect("accessToken 必须是字符串");
    assert!(!token.is_empty(), "accessToken 不能为空");
    println!("dingtalk access token passed: length={}", token.len());
}

#[tokio::test]
#[ignore = "需要 HBOT_REAL_DISCORD_TOKEN"]
async fn discord_bot_token_identifies_itself() {
    let Some(token) = required("HBOT_REAL_DISCORD_TOKEN") else {
        return;
    };
    let value = request(
        "https://discord.com/api/v10/users/@me",
        "GET",
        None,
        vec![("Authorization".to_owned(), format!("Bot {token}"))],
    )
    .await
    .expect("Discord users/@me 必须能拿到 JSON");
    let id = value["id"].as_str().expect("Discord 返回机器人 id");
    assert!(!id.is_empty(), "Discord 机器人 id 不能为空");
    println!("discord identity passed: id={id}");
}

#[tokio::test]
#[ignore = "需要 HBOT_REAL_WEBHOOK_URL / HBOT_REAL_WEBHOOK_SECRET，会真的向该地址发一条消息"]
async fn webhook_endpoint_accepts_a_signed_message() {
    let (Some(url), Some(secret)) = (
        required("HBOT_REAL_WEBHOOK_URL"),
        required("HBOT_REAL_WEBHOOK_SECRET"),
    ) else {
        return;
    };
    let body = json!({
        "id": format!("smoke-{}", std::process::id()),
        "text": "hbot webhook smoke",
        "senderId": "hbot",
        "conversationExternalId": "hbot-smoke",
        "kind": "private",
    })
    .to_string();
    let timestamp = hbot_adapters::platforms::common::now_millis().to_string();
    let signature = hbot_adapters::platforms::signing::hmac_sha256_hex(
        secret.as_bytes(),
        format!("{timestamp}.{body}").as_bytes(),
    );
    let result = http_request_full_with(
        &url,
        "POST",
        Some(body.as_bytes()),
        Some("application/json"),
        TIMEOUT,
        MAX_BYTES,
        &FetchOptions {
            headers: vec![
                ("X-HBot-Timestamp".to_owned(), timestamp),
                ("X-HBot-Signature".to_owned(), signature),
            ],
            ..FetchOptions::default()
        },
    )
    .await
    .expect("webhook smoke 请求必须得到响应");
    assert!(
        (200..300).contains(&result.status),
        "webhook smoke 收到 HTTP {}",
        result.status
    );
    println!("webhook smoke passed: HTTP {}", result.status);
}

#[tokio::test]
#[ignore = "需要 HBOT_REAL_GROUP_SMOKE=1 与 HBOT_REAL_FEISHU_MESSAGE_ID；会真实撤回该消息"]
async fn feishu_real_recall_own_message() {
    if !group_smoke_enabled() {
        return;
    }
    let (Some(app_id), Some(app_secret), Some(message_id)) = (
        required("HBOT_REAL_FEISHU_APP_ID"),
        required("HBOT_REAL_FEISHU_APP_SECRET"),
        required("HBOT_REAL_FEISHU_MESSAGE_ID"),
    ) else {
        return;
    };
    let token = feishu_tenant_token(&app_id, &app_secret).await;
    feishu_api(
        &token,
        "recall",
        "DELETE",
        &format!("/open-apis/im/v1/messages/{message_id}"),
        None,
    )
    .await;
    println!("feishu recall passed");
}

#[tokio::test]
#[ignore = "需要 HBOT_REAL_GROUP_SMOKE=1 与 ALLOW_ADMIN=1；会给测试用户加/删管理员"]
async fn feishu_real_admin_round_trip() {
    if !group_smoke_enabled() || !flag("HBOT_REAL_GROUP_ALLOW_ADMIN") {
        println!("skipping: 设置 HBOT_REAL_GROUP_ALLOW_ADMIN=1 才测试管理员");
        return;
    }
    let (Some(app_id), Some(app_secret), Some(chat_id), Some(user_id)) = (
        required("HBOT_REAL_FEISHU_APP_ID"),
        required("HBOT_REAL_FEISHU_APP_SECRET"),
        required("HBOT_REAL_FEISHU_CHAT_ID"),
        required("HBOT_REAL_FEISHU_USER_OPEN_ID"),
    ) else {
        return;
    };
    let token = feishu_tenant_token(&app_id, &app_secret).await;
    feishu_api(
        &token,
        "add_managers",
        "POST",
        &format!("/open-apis/im/v1/chats/{chat_id}/managers/add_managers?member_id_type=open_id"),
        Some(&json!({"manager_ids": [user_id]})),
    )
    .await;
    feishu_api(
        &token,
        "delete_managers",
        "POST",
        &format!(
            "/open-apis/im/v1/chats/{chat_id}/managers/delete_managers?member_id_type=open_id"
        ),
        Some(&json!({"manager_ids": [user_id]})),
    )
    .await;
    println!("feishu admin add/remove passed");
}

#[tokio::test]
#[ignore = "需要 HBOT_REAL_GROUP_SMOKE=1 与 ALLOW_BAN=1；会短暂全员禁言后立即恢复"]
async fn feishu_real_whole_ban_round_trip() {
    if !group_smoke_enabled() || !flag("HBOT_REAL_GROUP_ALLOW_BAN") {
        println!("skipping: 设置 HBOT_REAL_GROUP_ALLOW_BAN=1 才测试全员禁言");
        return;
    }
    let (Some(app_id), Some(app_secret), Some(chat_id)) = (
        required("HBOT_REAL_FEISHU_APP_ID"),
        required("HBOT_REAL_FEISHU_APP_SECRET"),
        required("HBOT_REAL_FEISHU_CHAT_ID"),
    ) else {
        return;
    };
    let token = feishu_tenant_token(&app_id, &app_secret).await;
    feishu_api(
        &token,
        "moderation only_owner",
        "PUT",
        &format!("/open-apis/im/v1/chats/{chat_id}/moderation?user_id_type=open_id"),
        Some(&json!({"moderation_setting": "only_owner"})),
    )
    .await;
    feishu_api(
        &token,
        "moderation all_members",
        "PUT",
        &format!("/open-apis/im/v1/chats/{chat_id}/moderation?user_id_type=open_id"),
        Some(&json!({"moderation_setting": "all_members"})),
    )
    .await;
    println!("feishu whole-ban on/off passed");
}

#[tokio::test]
#[ignore = "需要 HBOT_REAL_GROUP_SMOKE=1 与 ALLOW_KICK=1；会真的把测试用户移出群"]
async fn feishu_real_kick_test_member() {
    if !group_smoke_enabled() || !flag("HBOT_REAL_GROUP_ALLOW_KICK") {
        println!("skipping: 设置 HBOT_REAL_GROUP_ALLOW_KICK=1 才测试踢人");
        return;
    }
    let (Some(app_id), Some(app_secret), Some(chat_id), Some(user_id)) = (
        required("HBOT_REAL_FEISHU_APP_ID"),
        required("HBOT_REAL_FEISHU_APP_SECRET"),
        required("HBOT_REAL_FEISHU_CHAT_ID"),
        required("HBOT_REAL_FEISHU_USER_OPEN_ID"),
    ) else {
        return;
    };
    let token = feishu_tenant_token(&app_id, &app_secret).await;
    feishu_api(
        &token,
        "kick",
        "DELETE",
        &format!("/open-apis/im/v1/chats/{chat_id}/members?member_id_type=open_id"),
        Some(&json!({"id_list": [user_id]})),
    )
    .await;
    println!("feishu kick passed（测试用户需要自行重新入群）");
}

#[tokio::test]
#[ignore = "需要 HBOT_REAL_GROUP_SMOKE=1 与 HBOT_REAL_DISCORD_MESSAGE_ID；会真实撤回该消息"]
async fn discord_real_recall_own_message() {
    if !group_smoke_enabled() {
        return;
    }
    let (Some(token), Some(channel_id), Some(message_id)) = (
        required("HBOT_REAL_DISCORD_TOKEN"),
        required("HBOT_REAL_DISCORD_CHANNEL_ID"),
        required("HBOT_REAL_DISCORD_MESSAGE_ID"),
    ) else {
        return;
    };
    discord_api(
        &token,
        "recall",
        "DELETE",
        &format!("/channels/{channel_id}/messages/{message_id}"),
        None,
    )
    .await;
    println!("discord recall passed");
}

#[tokio::test]
#[ignore = "需要 HBOT_REAL_GROUP_SMOKE=1 与 ALLOW_TIMEOUT=1；会给测试用户 60 秒 timeout 后立即解除"]
async fn discord_real_timeout_round_trip() {
    if !group_smoke_enabled() || !flag("HBOT_REAL_GROUP_ALLOW_TIMEOUT") {
        println!("skipping: 设置 HBOT_REAL_GROUP_ALLOW_TIMEOUT=1 才测试 timeout");
        return;
    }
    let (Some(token), Some(channel_id), Some(user_id)) = (
        required("HBOT_REAL_DISCORD_TOKEN"),
        required("HBOT_REAL_DISCORD_CHANNEL_ID"),
        required("HBOT_REAL_DISCORD_USER_ID"),
    ) else {
        return;
    };
    let channel = discord_api(
        &token,
        "channel lookup",
        "GET",
        &format!("/channels/{channel_id}"),
        None,
    )
    .await;
    let guild_id = channel["guild_id"]
        .as_str()
        .expect("Discord 频道必须有 guild_id");
    discord_api(
        &token,
        "timeout",
        "PATCH",
        &format!("/guilds/{guild_id}/members/{user_id}"),
        Some(&json!({"communication_disabled_until": rfc3339_after(60)})),
    )
    .await;
    discord_api(
        &token,
        "clear timeout",
        "PATCH",
        &format!("/guilds/{guild_id}/members/{user_id}"),
        Some(&json!({"communication_disabled_until": null})),
    )
    .await;
    println!("discord timeout on/off passed");
}

#[tokio::test]
#[ignore = "需要 HBOT_REAL_GROUP_SMOKE=1 与 ALLOW_KICK=1；会真的把测试用户踢出服务器"]
async fn discord_real_kick_test_member() {
    if !group_smoke_enabled() || !flag("HBOT_REAL_GROUP_ALLOW_KICK") {
        println!("skipping: 设置 HBOT_REAL_GROUP_ALLOW_KICK=1 才测试踢人");
        return;
    }
    let (Some(token), Some(channel_id), Some(user_id)) = (
        required("HBOT_REAL_DISCORD_TOKEN"),
        required("HBOT_REAL_DISCORD_CHANNEL_ID"),
        required("HBOT_REAL_DISCORD_USER_ID"),
    ) else {
        return;
    };
    let channel = discord_api(
        &token,
        "channel lookup",
        "GET",
        &format!("/channels/{channel_id}"),
        None,
    )
    .await;
    let guild_id = channel["guild_id"]
        .as_str()
        .expect("Discord 频道必须有 guild_id");
    discord_api(
        &token,
        "kick",
        "DELETE",
        &format!("/guilds/{guild_id}/members/{user_id}"),
        None,
    )
    .await;
    println!("discord kick passed（测试用户需要自行重新加入服务器）");
}
