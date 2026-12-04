//! 出站附件读取与 multipart 表单：六个新平台共用。
//!
//! 路径已由宿主在入队前解析成绝对路径、核验过在项目根内且大小不超限；这里仍然
//! 再读一次并复核 5 MiB 上限——续发时文件可能变大，不能只信入队时的元数据。
//! 文件名只取路径最后一段，绝不把用户给的原始路径拼进 HTTP 头。

use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use hbot_core::AttachmentKind;

use crate::error::AdapterError;

/// 与 OneBot 出站附件同一个上限：5 MiB。
pub const MAX_OUTBOUND_ATTACHMENT_BYTES: u64 = 5 * 1024 * 1024;

/// 已读取的附件。
#[derive(Clone, Debug)]
pub struct OutboundFile {
    /// 原始分类（image / audio / file），平台据此选择消息类型。
    pub kind: AttachmentKind,
    /// 文件名（仅最后一段，已去掉路径与 CR/LF）。
    pub filename: String,
    /// 文件字节。
    pub bytes: Vec<u8>,
}

impl OutboundFile {
    /// 读取并复核附件。路径必须是绝对的；相对路径、非普通文件、超限都返回明确错误。
    pub fn read(kind: AttachmentKind, path: &str) -> Result<Self, AdapterError> {
        let path = Path::new(path);
        if !path.is_absolute() {
            return Err(AdapterError::unsupported(format!(
                "附件路径必须是宿主解析后的绝对路径：{}",
                path.display()
            )));
        }
        let metadata = std::fs::metadata(path).map_err(|error| {
            AdapterError::unsupported(format!("附件 {} 不可读：{error}", path.display()))
        })?;
        if !metadata.is_file() {
            return Err(AdapterError::unsupported(format!(
                "附件 {} 不是普通文件",
                path.display()
            )));
        }
        if metadata.len() > MAX_OUTBOUND_ATTACHMENT_BYTES {
            return Err(AdapterError::limit(format!(
                "附件 {} 有 {} 字节，超过 {} 字节上限",
                path.display(),
                metadata.len(),
                MAX_OUTBOUND_ATTACHMENT_BYTES
            )));
        }
        let file = std::fs::File::open(path).map_err(|error| {
            AdapterError::unsupported(format!("附件 {} 打不开：{error}", path.display()))
        })?;
        let mut bytes = Vec::new();
        file.take(MAX_OUTBOUND_ATTACHMENT_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| {
                AdapterError::unsupported(format!("附件 {} 读取失败：{error}", path.display()))
            })?;
        if bytes.len() as u64 > MAX_OUTBOUND_ATTACHMENT_BYTES {
            return Err(AdapterError::limit(format!(
                "附件 {} 读取后超过 {} 字节上限",
                path.display(),
                MAX_OUTBOUND_ATTACHMENT_BYTES
            )));
        }
        let filename = path
            .file_name()
            .and_then(|name| name.to_str())
            .map(sanitize_filename)
            .filter(|name| !name.is_empty())
            .ok_or_else(|| {
                AdapterError::unsupported(format!("附件 {} 没有可用文件名", path.display()))
            })?;
        Ok(Self {
            kind,
            filename,
            bytes,
        })
    }
}

/// multipart/form-data 表单。
pub struct MultipartForm {
    boundary: String,
    body: Vec<u8>,
}

impl MultipartForm {
    /// 建一个空表单；boundary 由时间戳 + 进程内序号生成，够用且不引随机库。
    pub fn new() -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
        Self {
            boundary: format!("hbot-{}-{sequence}", super::common::now_millis()),
            body: Vec::new(),
        }
    }

    /// 加一个普通字段。
    pub fn text(&mut self, name: &str, value: &str) {
        self.body
            .extend_from_slice(format!("--{}\r\n", self.boundary).as_bytes());
        self.body.extend_from_slice(
            format!(
                "Content-Disposition: form-data; name=\"{}\"\r\n\r\n",
                sanitize_header(name)
            )
            .as_bytes(),
        );
        self.body.extend_from_slice(value.as_bytes());
        self.body.extend_from_slice(b"\r\n");
    }

    /// 加一个文件字段（默认 `application/octet-stream`）。
    pub fn file(&mut self, name: &str, filename: &str, bytes: &[u8]) {
        self.file_with_type(name, filename, "application/octet-stream", bytes);
    }

    /// 加一个带 MIME 类型的文件字段；QQ 频道上传图片会用它标 `image/png` 等。
    pub fn file_with_type(&mut self, name: &str, filename: &str, content_type: &str, bytes: &[u8]) {
        self.body
            .extend_from_slice(format!("--{}\r\n", self.boundary).as_bytes());
        self.body.extend_from_slice(
            format!(
                "Content-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\n\
                 Content-Type: {}\r\n\r\n",
                sanitize_header(name),
                sanitize_filename(filename),
                sanitize_header(content_type)
            )
            .as_bytes(),
        );
        self.body.extend_from_slice(bytes);
        self.body.extend_from_slice(b"\r\n");
    }

    /// 收尾，返回 `(Content-Type, body)`。
    pub fn finish(mut self) -> (String, Vec<u8>) {
        self.body
            .extend_from_slice(format!("--{}--\r\n", self.boundary).as_bytes());
        (
            format!("multipart/form-data; boundary={}", self.boundary),
            self.body,
        )
    }
}

impl Default for MultipartForm {
    fn default() -> Self {
        Self::new()
    }
}

fn sanitize_filename(raw: &str) -> String {
    raw.replace(['\r', '\n', '"', '\\', '/'], "_")
}

fn sanitize_header(raw: &str) -> String {
    raw.replace(['\r', '\n', '"'], "_")
}
