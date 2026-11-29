//! 适配器入站用的最小 HTTP/1.1 服务端解析。
//!
//! 平台回调（通用 webhook / 飞书 / 企业微信）只需要「读一个请求、回一个响应」，
//! 不需要路由框架。这里刻意只实现这一档：
//!
//! - 只接受 `Content-Length`，拒绝 `Transfer-Encoding`（没有分块解析）；
//! - 请求头上限 64 KiB、正文由调用方给上限；
//! - 不支持 keep-alive：响应写完就关连接（`Connection: close`）。

use std::collections::BTreeMap;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::error::AdapterError;

/// 请求头上限（含请求行）。
pub const MAX_HEADER_BYTES: usize = 64 * 1024;

/// 解析后的入站请求。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpRequest {
    /// 方法（已转大写）。
    pub method: String,
    /// 路径（含 query，原样保留）。
    pub path: String,
    /// 头名字已小写；重复头保留最后一个。
    pub headers: BTreeMap<String, String>,
    /// 正文字节。
    pub body: Vec<u8>,
}

impl HttpRequest {
    /// 取一个头（大小写不敏感）。
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .get(&name.to_ascii_lowercase())
            .map(String::as_str)
    }

    /// 按 UTF-8 读正文；非 UTF-8 返回明确错误。
    pub fn text(&self) -> Result<&str, AdapterError> {
        std::str::from_utf8(&self.body)
            .map_err(|error| AdapterError::protocol(format!("request body is not UTF-8: {error}")))
    }
}

/// 要写回的响应。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpResponse {
    /// 状态码。
    pub status: u16,
    /// Content-Type；空表示不写。
    pub content_type: String,
    /// 正文。
    pub body: Vec<u8>,
}

impl HttpResponse {
    /// JSON 响应。
    pub fn json(status: u16, value: &serde_json::Value) -> Self {
        Self {
            status,
            content_type: "application/json; charset=utf-8".to_owned(),
            body: value.to_string().into_bytes(),
        }
    }

    /// 纯文本响应。
    pub fn text(status: u16, body: impl Into<String>) -> Self {
        Self {
            status,
            content_type: "text/plain; charset=utf-8".to_owned(),
            body: body.into().into_bytes(),
        }
    }

    /// 空响应。
    pub fn empty(status: u16) -> Self {
        Self {
            status,
            content_type: String::new(),
            body: Vec::new(),
        }
    }
}

/// 读一个请求；`max_body` 是正文上限。
pub async fn read_request<S>(stream: &mut S, max_body: usize) -> Result<HttpRequest, AdapterError>
where
    S: AsyncRead + Unpin,
{
    let mut buffer = Vec::new();
    let head_end = loop {
        if let Some(index) = find_subslice(&buffer, b"\r\n\r\n") {
            break index;
        }
        if buffer.len() > MAX_HEADER_BYTES {
            return Err(AdapterError::limit(format!(
                "request headers exceed {MAX_HEADER_BYTES} bytes"
            )));
        }
        let mut chunk = [0u8; 1024];
        let read = stream
            .read(&mut chunk)
            .await
            .map_err(|error| AdapterError::transport(format!("read request failed: {error}")))?;
        if read == 0 {
            return Err(AdapterError::protocol(
                "connection closed before request headers completed",
            ));
        }
        buffer.extend_from_slice(&chunk[..read]);
    };

    let head = std::str::from_utf8(&buffer[..head_end]).map_err(|error| {
        AdapterError::protocol(format!("request headers are not UTF-8: {error}"))
    })?;
    let mut lines = head.split("\r\n");
    let request_line = lines
        .next()
        .ok_or_else(|| AdapterError::protocol("request line is missing"))?;
    let mut parts = request_line.split_whitespace();
    let method = parts
        .next()
        .ok_or_else(|| AdapterError::protocol("request method is missing"))?
        .to_ascii_uppercase();
    let path = parts
        .next()
        .ok_or_else(|| AdapterError::protocol("request path is missing"))?
        .to_owned();
    let version = parts
        .next()
        .ok_or_else(|| AdapterError::protocol("request version is missing"))?;
    if !version.starts_with("HTTP/1.") {
        return Err(AdapterError::protocol(format!(
            "unsupported HTTP version `{version}`"
        )));
    }
    if !method
        .bytes()
        .all(|byte| byte.is_ascii_uppercase() || byte == b'-')
    {
        return Err(AdapterError::protocol(format!(
            "invalid request method `{method}`"
        )));
    }

    let mut headers = BTreeMap::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| AdapterError::protocol(format!("malformed header `{line}`")))?;
        let name = name.trim().to_ascii_lowercase();
        if name.is_empty()
            || !name.bytes().all(|byte| {
                byte.is_ascii_alphanumeric()
                    || matches!(
                        byte,
                        b'!' | b'#'
                            | b'$'
                            | b'%'
                            | b'&'
                            | b'\''
                            | b'*'
                            | b'+'
                            | b'-'
                            | b'.'
                            | b'^'
                            | b'_'
                            | b'`'
                            | b'|'
                            | b'~'
                    )
            })
        {
            return Err(AdapterError::protocol(format!(
                "invalid header name `{name}`"
            )));
        }
        headers.insert(name, value.trim().to_owned());
    }
    if headers.contains_key("transfer-encoding") {
        return Err(AdapterError::unsupported(
            "Transfer-Encoding is not supported; use Content-Length",
        ));
    }
    let content_length = match headers.get("content-length") {
        Some(value) => value
            .parse::<usize>()
            .map_err(|_| AdapterError::protocol(format!("invalid Content-Length `{value}`")))?,
        None => 0,
    };
    if content_length > max_body {
        return Err(AdapterError::limit(format!(
            "request body {content_length} exceeds {max_body} bytes"
        )));
    }

    let mut body = buffer[(head_end + 4)..].to_vec();
    while body.len() < content_length {
        let mut chunk = vec![0u8; content_length - body.len()];
        let read = stream.read(&mut chunk).await.map_err(|error| {
            AdapterError::transport(format!("read request body failed: {error}"))
        })?;
        if read == 0 {
            return Err(AdapterError::protocol(
                "connection closed before request body completed",
            ));
        }
        body.extend_from_slice(&chunk[..read]);
    }
    body.truncate(content_length);

    Ok(HttpRequest {
        method,
        path,
        headers,
        body,
    })
}

/// 写一个响应并关闭（带 `Connection: close`）。
pub async fn write_response<S>(stream: &mut S, response: &HttpResponse) -> Result<(), AdapterError>
where
    S: AsyncWrite + Unpin,
{
    let reason = match response.status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Response",
    };
    let mut head = format!(
        "HTTP/1.1 {} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n",
        response.status,
        response.body.len()
    );
    if !response.content_type.is_empty() {
        head.push_str("Content-Type: ");
        head.push_str(&response.content_type);
        head.push_str("\r\n");
    }
    head.push_str("\r\n");
    stream
        .write_all(head.as_bytes())
        .await
        .map_err(|error| AdapterError::transport(format!("write response failed: {error}")))?;
    stream
        .write_all(&response.body)
        .await
        .map_err(|error| AdapterError::transport(format!("write response body failed: {error}")))?;
    stream
        .shutdown()
        .await
        .map_err(|error| AdapterError::transport(format!("close response failed: {error}")))?;
    Ok(())
}

/// 在 `timeout` 内读一个请求；超时映射为 [`AdapterError::Timeout`]。
pub async fn read_request_with_timeout<S>(
    stream: &mut S,
    max_body: usize,
    timeout: Duration,
) -> Result<HttpRequest, AdapterError>
where
    S: AsyncRead + Unpin,
{
    tokio::time::timeout(timeout, read_request(stream, max_body))
        .await
        .map_err(|_| AdapterError::timeout("http request", timeout))?
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::{HttpResponse, read_request};
    use tokio::io::AsyncWriteExt;

    #[tokio::test]
    async fn reads_post_with_content_length_and_rejects_chunked() {
        let (mut client, mut server) = tokio::io::duplex(1024);
        client
            .write_all(
                b"POST /hook?x=1 HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\n\
                  Content-Length: 10\r\n\r\n{\"a\":true}",
            )
            .await
            .unwrap();
        let request = read_request(&mut server, 64).await.unwrap();
        assert_eq!(request.method, "POST");
        assert_eq!(request.path, "/hook?x=1");
        assert_eq!(request.text().unwrap(), "{\"a\":true}");
        assert!(request.header("Content-Type").is_some());
    }

    #[tokio::test]
    async fn chunked_and_oversize_are_rejected_before_body() {
        let (mut client, mut server) = tokio::io::duplex(1024);
        client
            .write_all(b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n")
            .await
            .unwrap();
        assert!(read_request(&mut server, 64).await.is_err());

        let (mut client, mut server) = tokio::io::duplex(1024);
        client
            .write_all(b"POST / HTTP/1.1\r\nContent-Length: 100\r\n\r\n")
            .await
            .unwrap();
        assert!(read_request(&mut server, 8).await.is_err());
        assert_eq!(HttpResponse::empty(202).status, 202);
    }
}
