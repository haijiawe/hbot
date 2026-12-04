//! 企业微信（WeCom）回调适配器。
//!
//! # 入站
//!
//! 企业微信要求公网回调 URL，本适配器在本机监听：
//!
//! - `GET <path>?msg_signature=...&timestamp=...&nonce=...&echostr=...`：校验签名、
//!   AES 解密 `echostr` 后原样返回明文（企业微信后台「验证 URL」）；
//! - `POST <path>?...`：校验 `msg_signature`，解密 XML 里的 `Encrypt`，取出
//!   `MsgType=text` 的 `Content` 入队；先回 `success`，由 outbox 主动发送回复。
//!
//! 加密方案按企业微信文档：`EncodingAESKey` 43 字符 → 32 字节 AES-256 key，
//! CBC IV 取 key 前 16 字节；明文 = 16 字节随机 + 4 字节大端长度 + 消息 + CorpID，
//! PKCS#7 填充。签名 = `sha1(sort(token, timestamp, nonce, encrypt))`。
//!
//! # 出站
//!
//! `gettoken` 取 access_token（缓存），群聊走 `appchat/send`，单聊走
//! `message/send`。图片/文件先 `media/upload` 换 `media_id`，再按
//! `msgtype=image/file` 发送。企业微信应用消息没有消息级引用字段，`reply_to` 不会被伪造成引用。

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use base64::Engine;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use hbot_core::{AttachmentKind, ConversationKind, GroupMember, GroupMemberRole};

use super::attachment::{MultipartForm, OutboundFile};
use super::common::{
    SharedHealth, get, lock, mark_connected, mark_disconnected, normalized, now_millis, parse_json,
    post_json, post_multipart, shared_health, touch,
};
use super::signing::{
    aes256_cbc_decrypt, aes256_cbc_encrypt, constant_time_hex_eq, decode_aes_key, percent_encode,
    sha1_hex, wecom_signature,
};
use crate::error::AdapterError;
use crate::normalize::NormalizedInbound;
use crate::server::{HttpResponse, read_request_with_timeout, write_response};

/// 平台标识。
pub const PLATFORM: &str = "wecom";

/// 默认企业微信 API 根。
pub const DEFAULT_API_BASE: &str = "https://qyapi.weixin.qq.com";

/// 入站正文上限。
pub const MAX_BODY_BYTES: usize = 1024 * 1024;

/// 企业微信配置。
#[derive(Clone, Debug)]
pub struct WecomConfig {
    /// 企业 CorpID。
    pub corp_id: String,
    /// 应用 AgentID。
    pub agent_id: i64,
    /// 应用 Secret。
    pub secret: String,
    /// 回调 Token。
    pub token: String,
    /// 回调 EncodingAESKey（43 字符）。
    pub encoding_aes_key: String,
    /// 回调监听端口。
    pub port: u16,
    /// 回调路径。
    pub path: String,
    /// API 根。
    pub api_base: String,
    /// HTTP 超时。
    pub timeout: Duration,
}

impl WecomConfig {
    /// 最小配置。
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        corp_id: impl Into<String>,
        agent_id: i64,
        secret: impl Into<String>,
        token: impl Into<String>,
        encoding_aes_key: impl Into<String>,
        port: u16,
    ) -> Self {
        Self {
            corp_id: corp_id.into(),
            agent_id,
            secret: secret.into(),
            token: token.into(),
            encoding_aes_key: encoding_aes_key.into(),
            port,
            path: "/wecom/events".to_owned(),
            api_base: DEFAULT_API_BASE.to_owned(),
            timeout: Duration::from_secs(10),
        }
    }
}

struct TokenCache {
    token: String,
    expires_at: Instant,
}

/// 已启动的企业微信客户端。
pub struct WecomClient {
    health: SharedHealth,
    corp_id: String,
    agent_id: i64,
    secret: String,
    api_base: String,
    timeout: Duration,
    token: Arc<Mutex<Option<TokenCache>>>,
    local_addr: SocketAddr,
    task: JoinHandle<()>,
}

impl Drop for WecomClient {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl WecomClient {
    /// 绑定回调端口并启动接收循环。
    pub async fn start(
        config: WecomConfig,
    ) -> Result<(Self, mpsc::Receiver<NormalizedInbound>), AdapterError> {
        if config.corp_id.trim().is_empty()
            || config.secret.trim().is_empty()
            || config.token.trim().is_empty()
        {
            return Err(AdapterError::protocol(
                "企业微信 corpId / secret / token 不能为空",
            ));
        }
        let aes_key = decode_aes_key(&config.encoding_aes_key)
            .map_err(|error| AdapterError::protocol(format!("EncodingAESKey 非法：{error}")))?;
        let path = normalize_path(&config.path)?;
        let api_base = config.api_base.trim().trim_end_matches('/').to_owned();
        if !api_base.starts_with("http://") && !api_base.starts_with("https://") {
            return Err(AdapterError::protocol(
                "企业微信 apiBase 必须是 http(s) 地址",
            ));
        }
        let listener = TcpListener::bind(("0.0.0.0", config.port))
            .await
            .map_err(|error| AdapterError::transport(format!("企业微信回调监听失败：{error}")))?;
        let local_addr = listener
            .local_addr()
            .map_err(|error| AdapterError::transport(format!("读取监听地址失败：{error}")))?;
        let (tx, rx) = mpsc::channel(1024);
        let health = shared_health();
        mark_connected(
            &health,
            Some(format!("http://{local_addr}{path}")),
            "企业微信回调正在监听",
        );
        let loop_health = Arc::clone(&health);
        let token = config.token.clone();
        let corp_id = config.corp_id.clone();
        let task = tokio::spawn(async move {
            loop {
                let (stream, _) = match listener.accept().await {
                    Ok(pair) => pair,
                    Err(error) => {
                        mark_disconnected(&loop_health, format!("accept 失败：{error}"));
                        break;
                    }
                };
                let tx = tx.clone();
                let health = Arc::clone(&loop_health);
                let token = token.clone();
                let corp_id = corp_id.clone();
                let path = path.clone();
                tokio::spawn(async move {
                    let mut stream = stream;
                    let response =
                        handle_request(&mut stream, &path, &token, aes_key, &corp_id, &tx, &health)
                            .await;
                    if let Err(error) = write_response(&mut stream, &response).await {
                        tracing::debug!(%error, "企业微信写响应失败");
                    }
                });
            }
        });
        Ok((
            Self {
                health,
                corp_id: config.corp_id,
                agent_id: config.agent_id,
                secret: config.secret,
                api_base,
                timeout: config.timeout,
                token: Arc::new(Mutex::new(None)),
                local_addr,
                task,
            },
            rx,
        ))
    }

    /// 实际监听地址。
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// 连接状态。
    pub fn health(&self) -> SharedHealth {
        Arc::clone(&self.health)
    }

    /// 主动发文本；群聊用 `appchat/send`，单聊用 `message/send`。
    pub async fn send_message(
        &self,
        conversation_external_id: &str,
        kind: ConversationKind,
        text: &str,
    ) -> Result<(), AdapterError> {
        self.send_payload(
            conversation_external_id,
            kind,
            "text",
            json!({"content": text}),
        )
        .await?;
        touch(&self.health);
        Ok(())
    }

    /// 发图片、音频或文件：先 `media/upload` 换 `media_id`，再按 `msgtype=image/file` 发送。
    /// 企业微信没有通用音频消息，音频按 `file` 媒体上传并作为文件消息发出。
    pub async fn send_attachment(
        &self,
        conversation_external_id: &str,
        kind: ConversationKind,
        attachment: AttachmentKind,
        path: &str,
    ) -> Result<(), AdapterError> {
        let file = OutboundFile::read(attachment, path)?;
        let token = self.access_token().await?;
        let msgtype = match file.kind {
            AttachmentKind::Image => "image",
            AttachmentKind::Audio | AttachmentKind::File => "file",
        };
        let upload_url = format!(
            "{}/cgi-bin/media/upload?access_token={}&type={msgtype}",
            self.api_base,
            percent_encode(&token)
        );
        let mut form = MultipartForm::new();
        form.file("media", &file.filename, &file.bytes);
        let response = post_multipart(
            &upload_url,
            form,
            Vec::new(),
            self.timeout.max(Duration::from_secs(30)),
        )
        .await?;
        let value = parse_json(&response)?;
        check_wecom_code(&value)?;
        let media_id = value
            .get("media_id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .ok_or_else(|| AdapterError::protocol("企业微信媒体上传没有返回 media_id"))?;
        self.send_payload(
            conversation_external_id,
            kind,
            msgtype,
            json!({"media_id": media_id}),
        )
        .await?;
        touch(&self.health);
        Ok(())
    }

    async fn send_payload(
        &self,
        conversation_external_id: &str,
        kind: ConversationKind,
        msgtype: &str,
        payload: Value,
    ) -> Result<(), AdapterError> {
        let token = self.access_token().await?;
        let group = matches!(kind, ConversationKind::Group | ConversationKind::Channel);
        let mut body = if group {
            json!({
                "chatid": conversation_external_id,
                "msgtype": msgtype,
            })
        } else {
            json!({
                "touser": conversation_external_id,
                "msgtype": msgtype,
                "agentid": self.agent_id,
                "safe": 0,
            })
        };
        body[msgtype] = payload;
        let endpoint = if group {
            "appchat/send"
        } else {
            "message/send"
        };
        let url = format!(
            "{}/cgi-bin/{endpoint}?access_token={}",
            self.api_base,
            percent_encode(&token)
        );
        let response = post_json(&url, &body, Vec::new(), self.timeout, MAX_BODY_BYTES).await?;
        check_wecom_code(&parse_json(&response)?)
    }

    /// 群管：把成员移出应用创建的群聊。
    ///
    /// 企业微信的 `/cgi-bin/appchat/update` 只允许操作**本应用创建**的群聊，且应用
    /// 可见范围必须是根部门；普通成员群不能由应用直接踢人。平台限制由平台错误码
    /// 返回，适配器不假装成功。
    pub async fn remove_chat_member(
        &self,
        chat_id: &str,
        user_id: &str,
    ) -> Result<(), AdapterError> {
        if chat_id.trim().is_empty() || user_id.trim().is_empty() {
            return Err(AdapterError::protocol(
                "企业微信踢人需要非空的 chatid 与 userid",
            ));
        }
        let token = self.access_token().await?;
        let url = format!(
            "{}/cgi-bin/appchat/update?access_token={}",
            self.api_base,
            percent_encode(&token)
        );
        let body = json!({
            "chatid": chat_id,
            "del_user_list": [user_id],
        });
        let response = post_json(&url, &body, Vec::new(), self.timeout, MAX_BODY_BYTES).await?;
        check_wecom_code(&parse_json(&response)?)?;
        touch(&self.health);
        Ok(())
    }

    /// 读取应用群成员。企业微信 `appchat/get` 一次返回整份 `userlist`，没有分页；
    /// 调用方（运行时适配器）再用 offset 游标切片。
    pub async fn list_chat_members(&self, chat_id: &str) -> Result<Vec<GroupMember>, AdapterError> {
        if chat_id.trim().is_empty() {
            return Err(AdapterError::protocol(
                "企业微信群成员查询需要非空的 chatid",
            ));
        }
        let token = self.access_token().await?;
        let url = format!(
            "{}/cgi-bin/appchat/get?access_token={}&chatid={}",
            self.api_base,
            percent_encode(&token),
            percent_encode(chat_id)
        );
        let response = get(&url, Vec::new(), self.timeout, MAX_BODY_BYTES).await?;
        let value = parse_json(&response)?;
        check_wecom_code(&value)?;
        let chat = value
            .get("chat_info")
            .ok_or_else(|| AdapterError::protocol("企业微信 appchat/get 缺少 chat_info"))?;
        let owner = chat
            .get("owner")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|owner| !owner.is_empty());
        let userlist = chat
            .get("userlist")
            .and_then(Value::as_array)
            .ok_or_else(|| AdapterError::protocol("企业微信 appchat/get 缺少 userlist"))?;
        let mut members = Vec::new();
        if let Some(owner) = owner {
            members.push(GroupMember {
                user: owner.to_owned(),
                username: owner.to_owned(),
                role: GroupMemberRole::Owner,
                bot: None,
                union_id: None,
                title: None,
            });
        }
        for user in userlist {
            let user = user
                .as_str()
                .map(str::trim)
                .filter(|user| !user.is_empty())
                .ok_or_else(|| {
                    AdapterError::protocol("企业微信 appchat/get 的 userlist 含非字符串")
                })?;
            if Some(user) == owner {
                continue;
            }
            members.push(GroupMember {
                user: user.to_owned(),
                username: user.to_owned(),
                role: GroupMemberRole::Member,
                bot: None,
                union_id: None,
                title: None,
            });
        }
        touch(&self.health);
        Ok(members)
    }

    async fn access_token(&self) -> Result<String, AdapterError> {
        if let Some(cache) = lock(&self.token).as_ref()
            && cache.expires_at > Instant::now() + Duration::from_secs(60)
        {
            return Ok(cache.token.clone());
        }
        let url = format!(
            "{}/cgi-bin/gettoken?corpid={}&corpsecret={}",
            self.api_base,
            percent_encode(&self.corp_id),
            percent_encode(&self.secret)
        );
        let response = get(&url, Vec::new(), self.timeout, MAX_BODY_BYTES).await?;
        let value = parse_json(&response)?;
        if value.get("errcode").and_then(Value::as_i64).unwrap_or(0) != 0 {
            return Err(AdapterError::protocol(format!(
                "企业微信 gettoken 失败：{}",
                value
                    .get("errmsg")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
            )));
        }
        let token = value
            .get("access_token")
            .and_then(Value::as_str)
            .filter(|token| !token.is_empty())
            .ok_or_else(|| AdapterError::protocol("企业微信没有返回 access_token"))?
            .to_owned();
        let expire = value
            .get("expires_in")
            .and_then(Value::as_u64)
            .unwrap_or(7200);
        *lock(&self.token) = Some(TokenCache {
            token: token.clone(),
            expires_at: Instant::now() + Duration::from_secs(expire),
        });
        Ok(token)
    }
}

/// 企业微信同样用 HTTP 200 + `errcode != 0` 表示业务失败。
fn check_wecom_code(value: &Value) -> Result<(), AdapterError> {
    match value.get("errcode").and_then(Value::as_i64) {
        Some(0) | None => Ok(()),
        Some(code) => {
            let message = value
                .get("errmsg")
                .and_then(Value::as_str)
                .unwrap_or("未知错误");
            Err(AdapterError::protocol(format!(
                "企业微信返回业务错误 errcode {code}：{}",
                super::common::truncate(message, 200)
            )))
        }
    }
}

async fn handle_request(
    stream: &mut tokio::net::TcpStream,
    path: &str,
    token: &str,
    aes_key: [u8; 32],
    corp_id: &str,
    tx: &mpsc::Sender<NormalizedInbound>,
    health: &SharedHealth,
) -> HttpResponse {
    let request =
        match read_request_with_timeout(stream, MAX_BODY_BYTES, Duration::from_secs(10)).await {
            Ok(request) => request,
            Err(error) => return HttpResponse::text(400, format!("读取请求失败：{error}")),
        };
    let query = request
        .path
        .split_once('?')
        .map(|(_, query)| query)
        .unwrap_or("");
    let query = parse_query(query);
    if request.method == "GET" && request.path.starts_with("/healthz") {
        return HttpResponse::json(200, &json!({ "ok": true }));
    }
    if request.path.split('?').next().unwrap_or(&request.path) != path {
        return HttpResponse::text(404, "路径不匹配");
    }
    let timestamp = query.get("timestamp").cloned().unwrap_or_default();
    let nonce = query.get("nonce").cloned().unwrap_or_default();
    let signature = query.get("msg_signature").cloned().unwrap_or_default();
    if timestamp.is_empty() || nonce.is_empty() || signature.is_empty() {
        return HttpResponse::text(401, "缺少企业微信签名参数");
    }
    if request.method == "GET" {
        let encrypt = query.get("echostr").cloned().unwrap_or_default();
        if encrypt.is_empty() {
            return HttpResponse::text(400, "缺少 echostr");
        }
        if !constant_time_hex_eq(
            &wecom_signature(token, &timestamp, &nonce, &encrypt),
            &signature.to_ascii_lowercase(),
        ) {
            return HttpResponse::text(401, "企业微信签名不匹配");
        }
        return match decrypt_echostr(&aes_key, &encrypt, corp_id) {
            Ok(plain) => HttpResponse::text(200, plain),
            Err(error) => HttpResponse::text(400, format!("echostr 解密失败：{error}")),
        };
    }
    if request.method != "POST" {
        return HttpResponse::text(405, "只接受 GET / POST");
    }
    let Ok(body) = request.text() else {
        return HttpResponse::text(400, "正文不是 UTF-8");
    };
    let Some(encrypt) = xml_value(body, "Encrypt") else {
        return HttpResponse::text(400, "XML 缺少 Encrypt");
    };
    if !constant_time_hex_eq(
        &wecom_signature(token, &timestamp, &nonce, &encrypt),
        &signature.to_ascii_lowercase(),
    ) {
        return HttpResponse::text(401, "企业微信签名不匹配");
    }
    let plain = match decrypt_message(&aes_key, &encrypt, corp_id) {
        Ok(plain) => plain,
        Err(error) => return HttpResponse::text(400, format!("消息解密失败：{error}")),
    };
    let inner = String::from_utf8_lossy(&plain);
    let Some(event) = normalize_xml(&inner) else {
        return HttpResponse::text(200, "success");
    };
    touch(health);
    if tx.send(event).await.is_err() {
        return HttpResponse::text(503, "supervisor 已关闭");
    }
    HttpResponse::text(200, "success")
}

/// 解密企业微信消息体：16 随机 + 4 长度 + 消息 + CorpID。
pub fn decrypt_message(key: &[u8; 32], encrypt: &str, corp_id: &str) -> Result<Vec<u8>, String> {
    let ciphertext = base64::engine::general_purpose::STANDARD
        .decode(encrypt)
        .map_err(|error| format!("密文不是合法 base64：{error}"))?;
    let plain = aes256_cbc_decrypt(key, &ciphertext)?;
    if plain.len() < 20 {
        return Err("解密后的消息太短".to_owned());
    }
    let length = u32::from_be_bytes([plain[16], plain[17], plain[18], plain[19]]) as usize;
    if length > plain.len().saturating_sub(20) {
        return Err("消息长度超过解密内容".to_owned());
    }
    let message = &plain[20..20 + length];
    let tail = &plain[20 + length..];
    if tail != corp_id.as_bytes() {
        return Err("CorpID 不匹配".to_owned());
    }
    Ok(message.to_vec())
}

/// URL 验证的 `echostr`：同样 AES 解密，但只取长度段后的内容。
pub fn decrypt_echostr(key: &[u8; 32], encrypt: &str, corp_id: &str) -> Result<String, String> {
    let plain = decrypt_message(key, encrypt, corp_id)?;
    String::from_utf8(plain).map_err(|error| format!("echostr 不是 UTF-8：{error}"))
}

/// 企业微信 XML 消息 → 归一化入站；非文本消息返回 `None`。
pub fn normalize_xml(xml: &str) -> Option<NormalizedInbound> {
    if xml_value(xml, "MsgType").as_deref() != Some("text") {
        return None;
    }
    let text = xml_value(xml, "Content")?;
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let sender = xml_value(xml, "FromUserName")?;
    let message_id =
        xml_value(xml, "MsgId").unwrap_or_else(|| format!("wc-{}-{}", sender, now_millis()));
    let chat_id = xml_value(xml, "ChatId");
    let kind = if chat_id.is_some() {
        ConversationKind::Group
    } else {
        ConversationKind::Private
    };
    let conversation = chat_id.unwrap_or_else(|| sender.clone());
    let create_time = xml_value(xml, "CreateTime")
        .and_then(|time| time.parse::<i64>().ok())
        .map(|seconds| seconds.saturating_mul(1000));
    Some(normalized(
        message_id,
        conversation,
        kind,
        sender,
        text,
        None,
        serde_json::json!({ "raw_xml": xml }),
        create_time,
    ))
}

/// 给测试用：按文档格式加密一条消息。
pub fn encrypt_for_test(key: &[u8; 32], message: &str, corp_id: &str) -> String {
    let mut plain = Vec::with_capacity(20 + message.len() + corp_id.len());
    plain.extend_from_slice(b"0123456789abcdef");
    plain.extend_from_slice(&(message.len() as u32).to_be_bytes());
    plain.extend_from_slice(message.as_bytes());
    plain.extend_from_slice(corp_id.as_bytes());
    base64::engine::general_purpose::STANDARD
        .encode(aes256_cbc_encrypt(key, &plain).expect("测试加密"))
}

fn xml_value(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)?;
    let content_start = start + open.len();
    let end = xml[content_start..].find(&close)? + content_start;
    let raw = &xml[content_start..end];
    let raw = raw
        .strip_prefix("<![CDATA[")
        .and_then(|raw| raw.strip_suffix("]]>"))
        .unwrap_or(raw);
    Some(raw.trim().to_owned())
}

fn parse_query(query: &str) -> std::collections::BTreeMap<String, String> {
    let mut values = std::collections::BTreeMap::new();
    for pair in query.split('&') {
        let Some((key, value)) = pair.split_once('=') else {
            continue;
        };
        values.insert(percent_decode(key), percent_decode(value));
    }
    values
}

fn percent_decode(raw: &str) -> String {
    let mut out = Vec::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = &raw[index + 1..index + 3];
            if let Ok(byte) = u8::from_str_radix(hex, 16) {
                out.push(byte);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn normalize_path(path: &str) -> Result<String, AdapterError> {
    let path = path.trim();
    if !path.starts_with('/') || path.contains('?') || path.contains('#') {
        return Err(AdapterError::protocol(
            "企业微信回调 path 必须以 / 开头且不含 query/fragment",
        ));
    }
    Ok(path.to_owned())
}

/// 给测试用：按企业微信规则造签名。
pub fn test_signature(token: &str, timestamp: &str, nonce: &str, encrypt: &str) -> String {
    wecom_signature(token, timestamp, nonce, encrypt)
}

/// 给测试用：`sha1` 直接暴露，便于断言签名格式。
pub fn test_sha1(input: &str) -> String {
    sha1_hex(input.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::{
        decrypt_message, encrypt_for_test, normalize_xml, test_sha1, test_signature, xml_value,
    };
    use hbot_core::ConversationKind;

    const KEY: [u8; 32] = [9u8; 32];

    #[test]
    fn xml_text_message_normalizes() {
        let xml = "<xml><ToUserName><![CDATA[corp]]></ToUserName>\
                   <FromUserName><![CDATA[user-1]]></FromUserName>\
                   <CreateTime>1700000000</CreateTime>\
                   <MsgType><![CDATA[text]]></MsgType>\
                   <Content><![CDATA[ 你好 ]]></Content>\
                   <MsgId>123</MsgId></xml>";
        let event = normalize_xml(xml).unwrap();
        assert_eq!(event.external_id, "123");
        assert_eq!(event.conversation_external_id, "user-1");
        assert_eq!(event.kind, ConversationKind::Private);
        assert_eq!(event.text, "你好");
        assert_eq!(xml_value(xml, "MsgType").as_deref(), Some("text"));
    }

    #[test]
    fn group_chat_uses_chat_id_and_non_text_is_skipped() {
        let xml = "<xml><FromUserName>u</FromUserName><MsgType>text</MsgType>\
                   <Content>hi</Content><MsgId>9</MsgId><ChatId>wr-1</ChatId></xml>";
        let event = normalize_xml(xml).unwrap();
        assert_eq!(event.conversation_external_id, "wr-1");
        assert_eq!(event.kind, ConversationKind::Group);
        assert!(normalize_xml("<xml><MsgType>image</MsgType></xml>").is_none());
    }

    #[test]
    fn aes_payload_round_trips_with_corp_check() {
        let encrypted = encrypt_for_test(&KEY, "hello", "corp-1");
        assert_eq!(
            decrypt_message(&KEY, &encrypted, "corp-1").unwrap(),
            b"hello"
        );
        assert!(decrypt_message(&KEY, &encrypted, "corp-2").is_err());
        assert_eq!(test_sha1("abc").len(), 40);
        assert_eq!(test_signature("t", "1", "n", "e").len(), 40);
    }
}
