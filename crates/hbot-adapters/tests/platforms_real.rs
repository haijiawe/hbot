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

fn required(name: &str) -> Option<String> {
    match env::var(name) {
        Ok(value) if !value.trim().is_empty() => Some(value),
        _ => {
            println!("skipping: missing {name}");
            None
        }
    }
}

async fn request(
    url: &str,
    method: &str,
    body: Option<&Value>,
    headers: Vec<(String, String)>,
) -> Result<Value, String> {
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
    let value: Value = serde_json::from_slice(&response.body)
        .map_err(|error| format!("非 JSON 响应（HTTP {}）：{error}", response.status))?;
    Ok(value)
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
