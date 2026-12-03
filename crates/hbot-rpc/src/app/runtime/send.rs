//! 出站端口的宿主实现：把 `ctx.send` / `ctx.notify` 交回 supervisor 的回复通道。
//!
//! ## 为什么复用 `replies` 而不是自己写 `outbound` 行
//!
//! `SandboxHandler.replies` 是这条 bot **唯一**的出口：handler 的返回值、定时器的
//! `ctx.reply`、主动消息全走它，到 `Outbox::enqueue` 才落 `outbound` 表。绕过去自己插一行
//! 会立刻长出第二份「目标怎么构造」的逻辑（`reply_to` 该不该填、`target_json` 放什么、
//! `conversation_id` 怎么派生），而两份总有对不上的一天。
//!
//! `Outbox::enqueue` 里的 `conversation_id` 是按 `(bot_id, external_id)` **确定性派生**的，
//! 但 `outbound.conversation_id` 有外键，所以发送前必须保证 `conversations` 行存在
//! （见 [`StoreSendQueue::ensure_target`]）—— 主动消息的常态正是「平台从没推过这个会话」。
//!
//! ## `reply_to` 恒为 `None`
//!
//! `ctx.send` 是**主动**消息：它不绑定任何入站事件，所以不得冒用某条旧消息的 ID 当
//! 引用（`AGENTS.md` §4.1）。被动回复仍走 handler 返回值那条路。
//!
//! ## 类型为什么可能要查库
//!
//! `ConversationRef` 必须带 `ConversationKind`，而调用点可以不写 `kind`。这时候只能
//! 去 `conversations` 表查这个会话（它就是适配器落地消息时记下的答案）；查不到、或者库里的
//! 值不是三种已知类型之一，就报 `NO_TARGET` 并要求调用点补 `kind` —— **不猜**。
//! 猜成 `private` 而目标其实是群，就是把消息发给错误的收件人。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hbot_bot::event::ConversationRef;
use hbot_bot::outbox::OutboundRequest;
use hbot_code::send::{SendFailure, SendQueue};
use hbot_core::{
    AttachmentKind, AttachmentRef, AttachmentRequest, BotId, Clock, ConversationKind, NotifyTarget,
    SendRequest,
};
use hbot_store::Store;
use tokio::sync::mpsc;

use crate::app::store_failed;

/// 远程附件临时文件名的进程内序号：同一纳秒内多次发送也不会撞名。
static OUTBOUND_TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// 出站端口的 store 实现（一个 bot 一个）。
pub struct StoreSendQueue {
    bot_id: BotId,
    /// 项目根：附件路径是相对它的，解析与根内校验都在这里做。
    project_root: PathBuf,
    store: Arc<Store>,
    /// supervisor 的回复通道：handler 返回值与主动消息共用同一条队列，顺序不会互相插队。
    replies: mpsc::Sender<OutboundRequest>,
    /// 补建会话行时写 `created_at`（与其它能力一致：时间只从注入的时钟取）。
    clock: Arc<dyn Clock>,
}

impl StoreSendQueue {
    /// 装配一个出站端口。
    #[must_use]
    pub fn new(
        bot_id: BotId,
        project_root: PathBuf,
        store: Arc<Store>,
        replies: mpsc::Sender<OutboundRequest>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            bot_id,
            project_root,
            store,
            replies,
            clock,
        }
    }

    /// 解析这次发送要用的会话类型，并确保目标会话行存在。
    ///
    /// 顺序是刻意的：**库里有的以库为准**（那是平台真实说过的），库里没有才用调用点给
    /// 的 `kind`；两处都没有就报 `NO_TARGET` 要求补 `kind` —— 不猜（猜成 `private` 而目标
    /// 其实是群，就是把消息发给错误的人）。
    ///
    /// 行不存在时补建：`outbound.conversation_id` 有外键，缺行会在出站那一刻撞
    /// `FOREIGN KEY constraint failed`，而那时 `ctx.send` 早就返回成功 —— 用户只会看到
    /// 「发了但对方没收到」。会话 ID 走 `hbot_bot::conversation_id_for` 的确定性派生，
    /// 与 supervisor 写 inbound 时用的是同一个函数，所以补建出来的行就是那一行。
    fn ensure_target(
        &self,
        conversation: &str,
        requested: Option<ConversationKind>,
    ) -> Result<ConversationKind, SendFailure> {
        let existing = self
            .store
            .get_conversation_by_external(&self.bot_id, conversation)
            .map_err(|error| SendFailure::Failed {
                reason: store_failed(error).to_string(),
            })?;

        let stored = existing
            .as_ref()
            .map(|row| crate::app::runtime::conversation_kind_from_str(&row.kind))
            .filter(|kind| *kind != ConversationKind::Unknown);
        let Some(kind) = stored.or(requested) else {
            return Err(SendFailure::NoTarget {
                conversation: conversation.to_owned(),
            });
        };

        if existing.is_none() {
            let row = hbot_store::Conversation {
                id: hbot_bot::conversation_id_for(&self.bot_id, conversation),
                bot_id: self.bot_id,
                external_id: conversation.to_owned(),
                kind: crate::app::runtime::conversation_kind_str(kind).to_owned(),
                created_at: self.clock.now().unix_millis(),
            };
            self.store
                .insert_conversation_if_absent(&row)
                .map_err(|error| SendFailure::Failed {
                    reason: store_failed(error).to_string(),
                })?;
        }
        Ok(kind)
    }
    /// 把用户给的相对路径解析成宿主要发的绝对路径。
    ///
    /// 本地路径三道判据缺一不可：
    /// 1. `canonicalize` 之后再比前缀 —— 只比拼接结果会漏符号链接（`link -> ..`）；
    /// 2. 必须在项目根内 —— 用户代码只能发自己项目里的文件；
    /// 3. 必须存在、是普通文件、不超大小上限 —— 否则发到平台那一刻才失败，
    ///    而那时 handler 早就返回成功，用户只会看到「发了但对方没收到」。
    ///
    /// `http(s)://` URL 走 [`Self::resolve_remote_attachment`]：域名授权 → 下载 →
    /// 校验类型与大小 → 写入宿主临时文件，最后同样沉淀成 [`AttachmentRef`] 的绝对路径。
    ///
    /// 错误文案只给相对路径或脱敏后的主机：这条 message 会进 run log 与模型上下文
    /// （AGENTS.md 坑 47），URL 查询串里可能有 token。
    fn resolve_attachment(
        &self,
        request: &AttachmentRequest,
    ) -> Result<AttachmentRef, SendFailure> {
        if is_remote_url(&request.path) {
            return self.resolve_remote_attachment(request);
        }
        let root = self
            .project_root
            .canonicalize()
            .map_err(|error| SendFailure::Failed {
                reason: format!("项目根不可读，附件 {} 无法核验：{error}", request.path),
            })?;
        let resolved =
            root.join(&request.path)
                .canonicalize()
                .map_err(|error| SendFailure::Failed {
                    reason: format!("附件 {} 不存在或不可读：{error}", request.path),
                })?;
        if !resolved.starts_with(&root) {
            return Err(SendFailure::Failed {
                reason: format!("附件 {} 解析到了项目根之外", request.path),
            });
        }
        let metadata = std::fs::metadata(&resolved).map_err(|error| SendFailure::Failed {
            reason: format!("附件 {} 不可读：{error}", request.path),
        })?;
        if !metadata.is_file() {
            return Err(SendFailure::Failed {
                reason: format!("附件 {} 不是普通文件", request.path),
            });
        }
        // 与适配器同一个上限：这里先挡住，用户拿到的是「文件太大」，而不是
        // 一条进了 outbox 又永远发不出去的死信。
        if metadata.len() > hbot_adapters::onebot::MAX_OUTBOUND_ATTACHMENT_BYTES {
            return Err(SendFailure::Failed {
                reason: format!(
                    "附件 {} 有 {} 字节，超过 {} 字节上限",
                    request.path,
                    metadata.len(),
                    hbot_adapters::onebot::MAX_OUTBOUND_ATTACHMENT_BYTES
                ),
            });
        }
        // 落库存绝对路径：续发时项目根可能已经变了（项目被移动/重开），
        // 存相对路径会在那一刻指向另一个文件。
        Ok(AttachmentRef::new(
            request.attachment,
            resolved.to_string_lossy().into_owned(),
        ))
    }

    /// 下载远程附件，并落成宿主临时文件。
    ///
    /// 这条路径只在功能包显式把 `http(s)://` 交给 `ctx.sendImage` / `ctx.sendFile`
    /// 时走到。四道闸：
    /// 1. 项目 `permissions.http` 域名白名单（与 `ctx.http` 同一套判断）；
    /// 2. `hbot-adapters` 的 SSRF 守卫、不跟随 3xx、超时与字节上限；
    /// 3. `sendImage` 只接受 `image/*`，避免把 HTML 错误页当图片发出去；
    /// 4. 写入 `std::env::temp_dir()` 的宿主临时目录，文件名不含 URL，避免路径注入。
    ///
    /// 临时文件不在项目根内，也不写项目目录：它只是这次出站的载体。出站表存的是
    /// 路径，续发时还要读它，所以不在入队后立刻删除；每次下载前清理 24 小时前的
    /// 同类临时文件，避免长期运行的宿主越积越多。
    fn resolve_remote_attachment(
        &self,
        request: &AttachmentRequest,
    ) -> Result<AttachmentRef, SendFailure> {
        let manifest =
            hbot_code::manifest::load(&self.project_root).map_err(|error| SendFailure::Failed {
                reason: format!("远程附件无法读取项目清单（permissions.http）：{error}"),
            })?;
        hbot_code::permissions::authorize(&manifest.permissions.http, &request.path).map_err(
            |error| SendFailure::Failed {
                reason: format!("远程附件域名未授权：{error}"),
            },
        )?;

        let response = fetch_remote_response(&request.path).map_err(|error| {
            // 适配器错误可能带完整 URL（含查询串），只写进日志，不回给模型。
            tracing::warn!(
                error = %hbot_core::redact_text(&error),
                "outbound remote attachment fetch failed"
            );
            SendFailure::Failed {
                reason: "远程附件下载失败（网络错误或目标不允许访问）".to_owned(),
            }
        })?;

        if !(200..=299).contains(&response.status) {
            return Err(SendFailure::Failed {
                reason: format!("远程附件返回 HTTP {}，没有下载", response.status),
            });
        }
        if response.truncated
            || response.body.len() > hbot_adapters::onebot::MAX_OUTBOUND_ATTACHMENT_BYTES as usize
        {
            return Err(SendFailure::Failed {
                reason: format!(
                    "远程附件超过 {} 字节上限",
                    hbot_adapters::onebot::MAX_OUTBOUND_ATTACHMENT_BYTES
                ),
            });
        }

        let content_type = response
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
            .map(|(_, value)| {
                value
                    .split(';')
                    .next()
                    .unwrap_or(value)
                    .trim()
                    .to_ascii_lowercase()
            })
            .unwrap_or_default();
        if let Some((label, prefix, function)) = match request.attachment {
            AttachmentKind::Image => Some(("图片", "image/", "sendImage")),
            AttachmentKind::Audio => Some(("音频", "audio/", "sendAudio")),
            AttachmentKind::File => None,
        } {
            if !content_type.starts_with(prefix) {
                return Err(SendFailure::Failed {
                    reason: format!(
                        "远程附件不是{label}（Content-Type: {}），{function} 拒绝发送",
                        if content_type.is_empty() {
                            "缺失"
                        } else {
                            &content_type
                        }
                    ),
                });
            }
            if response.body.is_empty() {
                return Err(SendFailure::Failed {
                    reason: format!("远程{label}是空文件，{function} 拒绝发送"),
                });
            }
        }

        cleanup_stale_outbound_temp_files();
        let extension = remote_file_extension(&request.path, &content_type);
        let sequence = OUTBOUND_TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default();
        let file_name = format!(
            "hbot-outbound-{}-{nanos}-{sequence}.{extension}",
            std::process::id()
        );
        let path = std::env::temp_dir().join(file_name);
        std::fs::write(&path, &response.body).map_err(|error| SendFailure::Failed {
            reason: format!("远程附件写入宿主临时文件失败：{error}"),
        })?;
        let metadata = std::fs::metadata(&path).map_err(|error| SendFailure::Failed {
            reason: format!("远程附件临时文件不可读：{error}"),
        })?;
        if !metadata.is_file()
            || metadata.len() > hbot_adapters::onebot::MAX_OUTBOUND_ATTACHMENT_BYTES
        {
            let _ = std::fs::remove_file(&path);
            return Err(SendFailure::Failed {
                reason: "远程附件临时文件核验失败（不是普通文件或超过大小上限）".to_owned(),
            });
        }
        Ok(AttachmentRef::new(
            request.attachment,
            path.to_string_lossy().into_owned(),
        ))
    }
}

/// 远程附件 URL 的形状判断（与 `hbot-core` 的校验同一口径）。
fn is_remote_url(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

/// 在一个独立线程的专用 runtime 里下载远程附件。
///
/// 不能依赖调用线程上的 runtime 上下文：`ctx.sendImage` 从 `spawn_blocking` 进来，
/// 测试和别的宿主调用点也可能在同步上下文里；而在 runtime worker 上直接 `block_on`
/// 会 panic。每次下载起一个短命 current-thread runtime，线程退出时一并回收，行为与
/// 调用点所在线程无关。
///
/// 15 秒超时、5 MiB 上限与 SSRF 守卫仍由 `http_fetch_full` 负责；本函数只负责
/// 把异步结果搬回同步的 `SendQueue` 接口。
fn fetch_remote_response(url: &str) -> Result<hbot_adapters::http::FullResponse, String> {
    let url = url.to_owned();
    std::thread::Builder::new()
        .name("hbot-remote-attachment".to_owned())
        .spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| format!("无法创建远程附件下载 runtime：{error}"))?;
            runtime
                .block_on(hbot_adapters::http::http_fetch_full(
                    &url,
                    Duration::from_secs(15),
                    hbot_adapters::onebot::MAX_OUTBOUND_ATTACHMENT_BYTES as usize,
                ))
                .map_err(|error| error.to_string())
        })
        .map_err(|error| format!("无法启动远程附件下载线程：{error}"))?
        .join()
        .map_err(|_| "远程附件下载线程异常退出".to_owned())?
}

/// 从 URL 末段或 Content-Type 里取一个安全扩展名；不认识就 `.bin`。
fn remote_file_extension(url: &str, content_type: &str) -> String {
    let from_url = url
        .split(['?', '#'])
        .next()
        .unwrap_or(url)
        .rsplit('/')
        .next()
        .and_then(|name| name.rsplit_once('.'))
        .map(|(_, extension)| extension)
        .filter(|extension| {
            (1..=8).contains(&extension.len())
                && extension.chars().all(|ch| ch.is_ascii_alphanumeric())
        });
    if let Some(extension) = from_url {
        return extension.to_ascii_lowercase();
    }
    match content_type {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/bmp" => "bmp",
        "image/svg+xml" => "svg",
        "audio/mpeg" => "mp3",
        "audio/mp4" => "m4a",
        "audio/ogg" => "ogg",
        "audio/wav" | "audio/x-wav" => "wav",
        "audio/aac" => "aac",
        "audio/flac" => "flac",
        "audio/webm" => "webm",
        "audio/amr" => "amr",
        "application/pdf" => "pdf",
        "text/plain" => "txt",
        _ => "bin",
    }
    .to_owned()
}

/// 清掉 24 小时前由本模块写出的临时附件；失败不影响本次发送。
fn cleanup_stale_outbound_temp_files() {
    let directory = std::env::temp_dir();
    let Ok(entries) = std::fs::read_dir(&directory) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if !name.starts_with("hbot-outbound-") {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let Ok(modified) = metadata.modified() else {
            continue;
        };
        let old = now
            .duration_since(modified)
            .map(|age| age > Duration::from_secs(24 * 60 * 60))
            .unwrap_or(false);
        if old {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

impl SendQueue for StoreSendQueue {
    fn send(&self, request: &SendRequest) -> Result<(), SendFailure> {
        let kind = self.ensure_target(&request.conversation, request.effective_kind())?;
        let outbound = OutboundRequest {
            conversation: ConversationRef::new(request.conversation.clone(), kind),
            text: request.text.clone(),
            reply_to: None,
            attachment: None,
            keyboard: None,
        };
        // 这里是同步上下文（`hbot-code` 已把端口调用放进 `spawn_blocking`），所以用
        // `blocking_send`：它在该线程上阻塞等待容量，不会把 reactor 卡住。
        self.replies
            .blocking_send(outbound)
            .map_err(|error| SendFailure::Failed {
                reason: format!("出站通道已关闭，消息没能交给 supervisor：{error}"),
            })
    }
    fn send_attachment(&self, request: &AttachmentRequest) -> Result<(), SendFailure> {
        let kind = self.ensure_target(&request.conversation, request.effective_kind())?;
        let attachment = self.resolve_attachment(request)?;
        let outbound = OutboundRequest {
            conversation: ConversationRef::new(request.conversation.clone(), kind),
            // 附件消息可以没有正文（「把这个发给张三」）。
            text: String::new(),
            reply_to: None,
            attachment: Some(attachment),
            keyboard: None,
        };
        self.replies
            .blocking_send(outbound)
            .map_err(|error| SendFailure::Failed {
                reason: format!("出站通道已关闭，附件没能交给 supervisor：{error}"),
            })
    }
}

impl std::fmt::Debug for StoreSendQueue {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("StoreSendQueue")
            .field("bot_id", &self.bot_id)
            .finish_non_exhaustive()
    }
}

/// 清单里声明的出站能力：`capabilities.send` 与 `capabilities.notify`。
///
/// 与 `declared_jobs` / `declared_schedules` 同一口径：清单是项目文件，改它除了指纹没有
/// 别的信号，所以每次装配时现读一遍，不在构造时快照（缓存会让「改了清单但 isolate 没换」
/// 变成静默失效，见 `AGENTS.md` §7 坑 59）。
#[must_use]
pub fn declared_egress(root: &Path) -> (bool, Option<NotifyTarget>) {
    let Ok(manifest) = hbot_code::manifest::load(root) else {
        return (false, None);
    };
    (
        manifest.capabilities.send(),
        manifest.capabilities.notify().cloned(),
    )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn declared_egress_of_a_missing_manifest_is_nothing() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        assert_eq!(declared_egress(&root), (false, None));
    }
}
