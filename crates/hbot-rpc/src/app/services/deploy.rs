//! 远端部署（`release_deploy`）：把一个**本地发布制品**推到用户给的 HTTPS 目标。
//!
//! 协议 `hbot.deploy/v1`：`POST` 一个 JSON，body 里带版本元数据与每个文件的
//! `{ path, sha256, contentBase64 }`。目标端必须自己决定怎么落盘、何时重启；
//! 本仓库只负责“把这一版原样送达并核对哈希”，**不承诺远端已经启动或健康**。
//!
//! 安全边界：
//! - 上传前重算 `artifact_hash`，与 `release.json` 不一致就拒绝（不把损坏制品推出去）；
//! - 只允许 `https`；只有回环地址允许 `http`（本地 mock / 内网自测）；
//! - 目标 URL 不允许用户名/密码、query、fragment（避免把凭据拼进日志或 URL）；
//! - token 只从环境变量 `HBOT_DEPLOY_TOKEN` 读，不落项目文件、不回显、不写日志；
//! - 不跟随重定向（`Policy::none`），响应体最多读 64 KiB。
//!
//! 目标端返回 **2xx** 才算成功；`4xx/5xx` 只回状态码与截断后的响应体。

use std::path::Path;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hbot_core::HbotError;
use reqwest::Url;
use serde::Serialize;

use super::releases::{self, ReleaseRecord};
use crate::app::AppState;
use crate::dto::{DeployResult, Response};

/// 部署协议版本。
pub const DEPLOY_SCHEMA_VERSION: &str = "hbot.deploy/v1";
/// 单次上传的解码后总字节上限（32 MiB）。超过就明确失败，不截断。
pub const MAX_DEPLOY_BYTES: u64 = 32 * 1024 * 1024;
/// 目标端响应体的读取上限。
pub const MAX_DEPLOY_RESPONSE_BYTES: usize = 64 * 1024;
/// 部署 token 的环境变量名。
pub const DEPLOY_TOKEN_ENV: &str = "HBOT_DEPLOY_TOKEN";

const DEPLOY_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DeployFile {
    path: String,
    sha256: String,
    content_base64: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DeployBody {
    schema_version: &'static str,
    project_name: String,
    version: String,
    artifact_hash: String,
    manifest_hash: String,
    bots_hash: String,
    files: Vec<DeployFile>,
}

/// 远端部署端口。
///
/// 命令层只负责“有没有项目、Bot 是否都停了”这两条前置条件；协议校验、制品读取与
/// HTTP 投递都在端口实现里。测试可以注入假实现，验证前置条件与错误映射。
#[async_trait::async_trait]
pub trait DeployService: Send + Sync {
    /// 把 `releases_root/<version>` 推到 `target`，返回 wire 形状的结果。
    async fn deploy(
        &self,
        project_root: &Path,
        releases_root: &Path,
        version: &str,
        target: &str,
    ) -> Result<DeployResult, HbotError>;
}

/// 生产实现：`hbot.deploy/v1` over HTTPS。
pub struct HttpDeployService;

#[async_trait::async_trait]
impl DeployService for HttpDeployService {
    async fn deploy(
        &self,
        project_root: &Path,
        releases_root: &Path,
        version: &str,
        target: &str,
    ) -> Result<DeployResult, HbotError> {
        let version = releases::normalize_version(version)
            .ok_or_else(|| HbotError::invalid("版本号必须是 v1、v2 这样的正整数"))?;
        let target = parse_target(target)?;
        let record = releases::read_record(&releases_root.join(&version).join("release.json"))?;
        let files_dir = releases_root.join(&version).join("files");
        let body = build_body(project_root, &files_dir, &record)?;
        let token = std::env::var(DEPLOY_TOKEN_ENV)
            .ok()
            .filter(|value| !value.trim().is_empty());
        if token.is_none() && !is_loopback(&target) {
            return Err(HbotError::invalid(format!(
                "远端目标不在本机：先设置环境变量 {DEPLOY_TOKEN_ENV}（token 不写进项目文件）"
            )));
        }
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(DEPLOY_TIMEOUT)
            .build()
            .map_err(|error| HbotError::internal(format!("创建部署 HTTP 客户端失败：{error}")))?;
        let started = Instant::now();
        let (status, response_body) = post(&client, &target, token.as_deref(), &body).await?;
        if !(200..300).contains(&status) {
            let hint = if status == 401 || status == 403 {
                format!("；目标端拒绝认证（检查 {DEPLOY_TOKEN_ENV}）")
            } else {
                String::new()
            };
            let detail = truncate(&redact(&response_body, token.as_deref()), 240);
            return Err(HbotError::invalid(format!(
                "目标端返回 {status}{hint}：{detail}"
            )));
        }
        let file_count = body.files.len();
        let size_bytes = body
            .files
            .iter()
            .try_fold(0_u64, |total, file| {
                total.checked_add(decoded_len(&file.content_base64))
            })
            .unwrap_or(u64::MAX);
        Ok(DeployResult {
            version: record.version,
            target: target.to_string(),
            status,
            file_count: u32::try_from(file_count).unwrap_or(u32::MAX),
            size_bytes,
            artifact_hash: record.artifact_hash,
            duration_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        })
    }
}

/// 远端部署入口（`release_deploy`）：前置条件在命令层，协议与投递在端口。
pub async fn deploy(state: &AppState, version: &str, target: &str) -> Response {
    let Some(root) = state.project_root() else {
        return failed(HbotError::invalid(
            "没有打开的项目：远端部署只能推当前项目的版本",
        ));
    };
    if !state.bots().running().is_empty() {
        return failed(HbotError::conflict(
            "部署前先停止所有 Bot：避免本地还在写文件时把半成品推出去",
        ));
    }
    let releases_root = releases::releases_root(state, &root);
    match state
        .deploy()
        .deploy(&root, &releases_root, version, target)
        .await
    {
        Ok(result) => json_ok(result),
        Err(error) => failed(error),
    }
}

/// 解析并校验目标 URL：HTTPS，或回环地址的 HTTP。
fn parse_target(raw: &str) -> Result<Url, HbotError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(HbotError::invalid("部署目标不能为空"));
    }
    let url = Url::parse(trimmed)
        .map_err(|error| HbotError::invalid(format!("部署目标不是合法 URL：{error}")))?;
    if url.username() != "" || url.password().is_some() {
        return Err(HbotError::invalid(
            "部署目标不能带用户名/密码：认证只用环境变量里的 token",
        ));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(HbotError::invalid(
            "部署目标不能带 query / fragment：避免把凭据拼进 URL",
        ));
    }
    match url.scheme() {
        "https" => {}
        "http" if is_loopback(&url) => {}
        "http" => {
            return Err(HbotError::invalid(
                "只有回环地址（localhost / 127.0.0.1 / ::1）允许 HTTP；其它目标必须 HTTPS",
            ));
        }
        other => {
            return Err(HbotError::invalid(format!(
                "部署目标只支持 http(s)，收到 `{other}`"
            )));
        }
    }
    if url.host_str().is_none() {
        return Err(HbotError::invalid("部署目标缺少主机名"));
    }
    Ok(url)
}

fn is_loopback(url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let trimmed = host.trim_start_matches('[').trim_end_matches(']');
    if trimmed.eq_ignore_ascii_case("localhost") {
        return true;
    }
    trimmed
        .parse::<std::net::IpAddr>()
        .map(|address| address.is_loopback())
        .unwrap_or(false)
}

/// 读制品文件、重算哈希、组装上传 body。
fn build_body(
    project_root: &Path,
    files_dir: &Path,
    record: &ReleaseRecord,
) -> Result<DeployBody, HbotError> {
    let files = releases::source_files(files_dir, false)?;
    let (hash, file_count, size_bytes) = releases::hash_files(files_dir, &files)?;
    if hash != record.artifact_hash {
        return Err(HbotError::conflict(format!(
            "版本 {} 的制品哈希不一致：拒绝上传（制品可能被改动或损坏）",
            record.version
        )));
    }
    if size_bytes > MAX_DEPLOY_BYTES {
        return Err(HbotError::invalid(format!(
            "制品 {} 字节，超过部署上限 {} MiB",
            size_bytes,
            MAX_DEPLOY_BYTES / (1024 * 1024)
        )));
    }
    if file_count != record.file_count {
        return Err(HbotError::conflict(format!(
            "版本 {} 的文件数与 release.json 不一致：拒绝上传",
            record.version
        )));
    }
    let mut out = Vec::with_capacity(files.len());
    for rel in &files {
        let path = files_dir.join(rel);
        let bytes = std::fs::read(&path).map_err(|error| {
            HbotError::internal(format!("读取制品文件失败（只报文件名）：{error}"))
        })?;
        out.push(DeployFile {
            path: rel.to_string_lossy().replace('\\', "/"),
            sha256: blake3::hash(&bytes).to_hex().to_string(),
            content_base64: STANDARD.encode(bytes),
        });
    }
    Ok(DeployBody {
        schema_version: DEPLOY_SCHEMA_VERSION,
        project_name: project_root
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.trim().is_empty())
            .unwrap_or("project")
            .to_owned(),
        version: record.version.clone(),
        artifact_hash: record.artifact_hash.clone(),
        manifest_hash: record.manifest_hash.clone(),
        bots_hash: record.bots_hash.clone(),
        files: out,
    })
}

async fn post(
    client: &reqwest::Client,
    target: &Url,
    token: Option<&str>,
    body: &DeployBody,
) -> Result<(u16, String), HbotError> {
    let mut request = client
        .post(target.clone())
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .json(body);
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    let response = request
        .send()
        .await
        .map_err(|error| HbotError::internal(format!("部署请求失败（不报 token）：{error}")))?;
    let status = response.status().as_u16();
    let bytes = response
        .bytes()
        .await
        .map_err(|error| HbotError::internal(format!("读取目标端响应失败：{error}")))?;
    if bytes.len() > MAX_DEPLOY_RESPONSE_BYTES {
        return Ok((
            status,
            format!(
                "响应体超过 {} KiB（已截断）",
                MAX_DEPLOY_RESPONSE_BYTES / 1024
            ),
        ));
    }
    Ok((status, String::from_utf8_lossy(&bytes).into_owned()))
}

fn decoded_len(base64: &str) -> u64 {
    STANDARD
        .decode(base64)
        .map(|bytes| u64::try_from(bytes.len()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

fn truncate(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

fn redact(text: &str, token: Option<&str>) -> String {
    match token {
        Some(token) if !token.is_empty() => text.replace(token, "<redacted>"),
        _ => text.to_owned(),
    }
}

fn json_ok<T: Serialize>(value: T) -> Response {
    match serde_json::to_value(value) {
        Ok(value) => Response::with_data(value),
        Err(error) => failed(HbotError::internal(format!("序列化部署响应失败：{error}"))),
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

    fn record() -> ReleaseRecord {
        ReleaseRecord {
            version: "v1".to_owned(),
            created_at: hbot_core::Timestamp::from_unix_millis(0),
            artifact_hash: "hash".to_owned(),
            manifest_hash: "manifest".to_owned(),
            file_count: 1,
            size_bytes: 3,
            bots_hash: "bots".to_owned(),
            bots_count: 1,
        }
    }

    #[test]
    fn https_is_the_default_and_http_is_loopback_only() {
        assert!(parse_target("https://deploy.example.com/v1").is_ok());
        assert!(parse_target("http://127.0.0.1:8080/deploy").is_ok());
        assert!(parse_target("http://localhost:9000").is_ok());
        assert!(parse_target("http://[::1]:9000").is_ok());
        assert!(parse_target("http://deploy.example.com/v1").is_err());
    }

    #[test]
    fn credentials_and_query_are_refused() {
        assert!(parse_target("https://user:pass@deploy.example.com").is_err());
        assert!(parse_target("https://deploy.example.com?token=secret").is_err());
        assert!(parse_target("https://deploy.example.com#frag").is_err());
        assert!(parse_target("ftp://deploy.example.com").is_err());
        assert!(parse_target("  ").is_err());
    }

    #[test]
    fn body_contains_hashes_and_base64_but_not_absolute_paths() {
        let dir = std::env::temp_dir().join(format!(
            "hbot-deploy-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        ));
        std::fs::create_dir_all(dir.join("src")).expect("mkdir");
        std::fs::write(dir.join("src/main.ts"), b"abc").expect("write");
        let files = releases::source_files(&dir, false).expect("files");
        let (artifact, count, size) = releases::hash_files(&dir, &files).expect("hash");
        let mut record = record();
        record.artifact_hash = artifact;
        record.file_count = count;
        record.size_bytes = size;
        let body = build_body(Path::new("/proj"), &dir, &record).expect("body");
        assert_eq!(body.files.len(), 1);
        assert_eq!(body.files[0].path, "src/main.ts");
        assert!(body.files[0].path.contains('/'));
        assert_eq!(body.files[0].content_base64, STANDARD.encode(b"abc"));
        assert!(!body.files[0].path.contains(dir.to_string_lossy().as_ref()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn loopback_post_sends_the_json_and_reads_the_status() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let address = listener.local_addr().expect("addr");
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.expect("accept");
            let mut stream = stream;
            let request = read_request(&mut stream).await;
            let mut headers = request.split("\r\n\r\n");
            let header = headers.next().unwrap_or_default();
            let content_length = header
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    if name.eq_ignore_ascii_case("content-length") {
                        value.trim().parse::<usize>().ok()
                    } else {
                        None
                    }
                })
                .expect("content-length");
            assert_eq!(
                headers.next().unwrap_or_default().len(),
                content_length,
                "body 与 content-length 一致"
            );
            let mut response = Vec::new();
            response.extend_from_slice(b"HTTP/1.1 201 Created\r\ncontent-length: 2\r\n\r\nok");
            use tokio::io::AsyncWriteExt as _;
            stream.write_all(&response).await.expect("write");
        });
        let body = DeployBody {
            schema_version: DEPLOY_SCHEMA_VERSION,
            project_name: "proj".to_owned(),
            version: "v1".to_owned(),
            artifact_hash: "hash".to_owned(),
            manifest_hash: "manifest".to_owned(),
            bots_hash: "bots".to_owned(),
            files: vec![DeployFile {
                path: "src/main.ts".to_owned(),
                sha256: "sha".to_owned(),
                content_base64: STANDARD.encode(b"abc"),
            }],
        };
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(DEPLOY_TIMEOUT)
            .build()
            .expect("client");
        let target = Url::parse(&format!("http://{address}/deploy")).expect("url");
        let (status, response) = post(&client, &target, Some("secret"), &body)
            .await
            .expect("post");
        assert_eq!(status, 201);
        assert_eq!(response, "ok");
        server.await.expect("server");
    }

    async fn read_request(stream: &mut tokio::net::TcpStream) -> String {
        use tokio::io::AsyncReadExt as _;
        let mut buf = Vec::new();
        let mut chunk = [0_u8; 1024];
        loop {
            let read = stream.read(&mut chunk).await.expect("read");
            if read == 0 {
                break;
            }
            buf.extend_from_slice(&chunk[..read]);
            if let Some(index) = find_header_end(&buf) {
                let header = String::from_utf8_lossy(&buf[..index]).into_owned();
                let length = header
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        if name.eq_ignore_ascii_case("content-length") {
                            value.trim().parse::<usize>().ok()
                        } else {
                            None
                        }
                    })
                    .unwrap_or(0);
                let expected = index + 4 + length;
                while buf.len() < expected {
                    let read = stream.read(&mut chunk).await.expect("read body");
                    if read == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..read]);
                }
                break;
            }
        }
        String::from_utf8(buf).expect("utf8")
    }

    fn find_header_end(bytes: &[u8]) -> Option<usize> {
        bytes.windows(4).position(|window| window == b"\r\n\r\n")
    }

    struct FakeDeploy {
        calls: std::sync::atomic::AtomicUsize,
    }

    #[async_trait::async_trait]
    impl DeployService for FakeDeploy {
        async fn deploy(
            &self,
            _project_root: &Path,
            _releases_root: &Path,
            version: &str,
            target: &str,
        ) -> Result<DeployResult, HbotError> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(DeployResult {
                version: version.to_owned(),
                target: target.to_owned(),
                status: 200,
                file_count: 0,
                size_bytes: 0,
                artifact_hash: String::new(),
                duration_ms: 0,
            })
        }
    }

    /// 命令层检查完前置条件后，协议与投递全部交给注入的端口。
    #[tokio::test]
    async fn deploy_uses_the_injected_service() {
        let (_dir, state, _project) =
            crate::app::test_support::async_temp_state_with_project().await;
        let service = std::sync::Arc::new(FakeDeploy {
            calls: std::sync::atomic::AtomicUsize::new(0),
        });
        let state = state.with_deploy(service.clone());

        let _ = super::deploy(&state, "v1", "https://deploy.example.com").await;
        assert_eq!(service.calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    }
}
