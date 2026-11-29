//! `custom` 平台适配器：把一个项目内 Node 子进程当作消息平台。
//!
//! 进程由 [`CustomBotAdapter::subscribe`] 启动，stdin/stdout 走
//! [`super::protocol`] 的 JSON Lines；stderr 只当日志。生命周期的兜底是
//! `kill_on_drop(true)` + 订阅通道关闭时的清理任务：supervisor 停止、任务 panic 或进程
//! 退出都不会留下孤儿 Node。
//!
//! 为什么不是每次消息起一个插件进程：游戏 SDK / 私有协议这类连接是有状态的，必须常驻。
//! 为什么不让清单写任意命令：那等于绕过 `run_command` 的程序白名单；清单的 `command`
//! 必须与 `agent.json` 的 `pluginNode` 完全相同。

use std::collections::HashMap;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use hbot_bot::{AdapterHealth, AdapterSubscription, BotAdapter, OutboundEnvelope, PlatformEvent};
use hbot_core::{BotId, HbotError};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{Mutex, Notify, mpsc, oneshot};

use super::manifest::LoadedCustomBot;
use super::protocol::{self, ChildEvent};

/// 入站通道容量：与其它适配器同一档（有界，读任务背压）。
const INBOUND_CAPACITY: usize = 64;

/// 握手失败时最多回填多少行 stderr，避免把整段构建日志塞进错误。
const MAX_STDERR_TAIL_LINES: usize = 20;

/// 等待 `outbound_result` 的 ack 表：出站 id → 一次性回执。
type PendingAcks = Arc<Mutex<HashMap<String, oneshot::Sender<Result<(), String>>>>>;

/// 一个正在跑的 `custom` Bot。
pub struct CustomBotAdapter {
    bot_id: BotId,
    loaded: LoadedCustomBot,
    shared: Arc<Shared>,
}

struct Shared {
    process: Mutex<Option<ChildProcess>>,
    ready: AtomicBool,
    exited: Notify,
    /// 最近几行子进程 stderr；只在握手失败时回填给错误，不进入正常日志流。
    stderr_tail: Mutex<Vec<String>>,
}

struct ChildProcess {
    child: Child,
    stdin: ChildStdin,
    pending: PendingAcks,
}

impl CustomBotAdapter {
    /// 用已经验证过的清单造适配器；真正起进程在 `subscribe`。
    pub fn new(bot_id: BotId, loaded: LoadedCustomBot) -> Self {
        Self {
            bot_id,
            loaded,
            shared: Arc::new(Shared {
                process: Mutex::new(None),
                ready: AtomicBool::new(false),
                exited: Notify::new(),
                stderr_tail: Mutex::new(Vec::new()),
            }),
        }
    }

    async fn stop_child(&self) {
        stop_process(&self.shared).await;
    }

    /// 给一次性探针用：不等订阅通道关闭，主动走与 `bot_stop` 同一套收尾。
    pub(crate) async fn shutdown(&self) {
        self.stop_child().await;
    }
}

/// 先给子进程一条 `stop` 与一个很短的退出窗口；不读 stdin 的脚本走 kill。
///
/// 这段同时被 `subscribe` 开头的清理和订阅关闭后的清理任务调用：正常 `bot_stop`
/// 走的是后者。只 `start_kill` 不发 `stop` 会让脚本来不及 flush 自己的收尾
/// （例如断线、保存状态），所以协议里的 `stop` 必须在这里真的发出去。
async fn stop_process(shared: &Shared) {
    shared.ready.store(false, Ordering::SeqCst);
    let mut guard = shared.process.lock().await;
    if let Some(mut state) = guard.take() {
        let _ = tokio::time::timeout(
            std::time::Duration::from_millis(100),
            write_line(&mut state.stdin, &protocol::stop_line()),
        )
        .await;
        if tokio::time::timeout(std::time::Duration::from_millis(300), state.child.wait())
            .await
            .is_err()
        {
            let _ = state.child.start_kill();
        }
        let _ = state.child.wait().await;
    }
}

async fn stderr_tail(shared: &Shared) -> String {
    let tail = shared.stderr_tail.lock().await;
    let start = tail.len().saturating_sub(MAX_STDERR_TAIL_LINES);
    tail.iter()
        .skip(start)
        .cloned()
        .collect::<Vec<_>>()
        .join("\n")
}

#[async_trait]
impl BotAdapter for CustomBotAdapter {
    fn id(&self) -> &'static str {
        super::PLATFORM
    }

    fn health(&self) -> AdapterHealth {
        if self.shared.ready.load(Ordering::SeqCst) {
            AdapterHealth::connected(format!(
                "自定义 Bot `{}` 子进程已就绪（stdio JSONL）",
                self.loaded.manifest.name
            ))
        } else {
            AdapterHealth::disconnected(format!(
                "自定义 Bot `{}` 子进程未启动或已退出",
                self.loaded.manifest.name
            ))
        }
    }

    async fn subscribe(&self) -> Result<AdapterSubscription, HbotError> {
        self.stop_child().await;
        self.shared.stderr_tail.lock().await.clear();

        let manifest = &self.loaded.manifest;
        let mut command = Command::new(&manifest.command);
        command
            .args(&manifest.args)
            .current_dir(&self.loaded.dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .env_clear();
        for key in inherited_env_keys() {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        for (key, value) in &manifest.env {
            command.env(key, value);
        }

        let mut child = command.spawn().map_err(|error| {
            HbotError::invalid(format!(
                "自定义 Bot `{}` 启动失败：`{}` 起不来（{error}）。确认 `pluginNode` 指向可执行的 Node",
                manifest.id, manifest.command
            ))
        })?;
        let Some(stdin) = child.stdin.take() else {
            let _ = child.start_kill();
            return Err(HbotError::internal("自定义 Bot 子进程没有 stdin"));
        };
        let Some(stdout) = child.stdout.take() else {
            let _ = child.start_kill();
            return Err(HbotError::internal("自定义 Bot 子进程没有 stdout"));
        };
        let Some(stderr) = child.stderr.take() else {
            let _ = child.start_kill();
            return Err(HbotError::internal("自定义 Bot 子进程没有 stderr"));
        };

        let pending: PendingAcks = Arc::new(Mutex::new(HashMap::new()));
        let (tx, rx) = mpsc::channel::<PlatformEvent>(INBOUND_CAPACITY);
        let (ready_tx, ready_rx) = oneshot::channel::<()>();
        let watch = tx.clone();

        let shared = Arc::clone(&self.shared);
        let bot_id = self.bot_id;
        let pending_for_reader = Arc::clone(&pending);
        tokio::spawn(async move {
            read_child(
                bot_id,
                stdout,
                tx,
                ready_tx,
                pending_for_reader,
                Arc::clone(&shared),
            )
            .await;
        });

        let shared_for_stderr = Arc::clone(&self.shared);
        let stderr_bot = self.bot_id;
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                tracing::info!(bot = %stderr_bot, "custom_bot: {line}");
                let mut tail = shared_for_stderr.stderr_tail.lock().await;
                if tail.len() >= MAX_STDERR_TAIL_LINES {
                    tail.remove(0);
                }
                tail.push(line);
            }
            shared_for_stderr.exited.notify_waiters();
        });

        let shared_for_cleanup = Arc::clone(&self.shared);
        tokio::spawn(async move {
            tokio::select! {
                _ = watch.closed() => {}
                _ = shared_for_cleanup.exited.notified() => {}
            }
            // 订阅关闭（`bot_stop` / supervisor 退出）走与 `stop_child` 同一套收尾：
            // 先发 stop 再 kill，不能只 kill 把脚本的收尾吞掉。
            stop_process(&shared_for_cleanup).await;
        });

        let mut stdin = stdin;
        let hello = protocol::hello_line(&self.bot_id.to_string(), &manifest.name);
        write_line(&mut stdin, &hello)
            .await
            .map_err(|error| HbotError::internal(format!("写自定义 Bot hello 失败：{error}")))?;

        {
            let mut guard = self.shared.process.lock().await;
            guard.replace(ChildProcess {
                child,
                stdin,
                pending: Arc::clone(&pending),
            });
        }

        let ready = tokio::time::timeout(
            std::time::Duration::from_millis(manifest.ready_timeout_ms),
            ready_rx,
        )
        .await;
        match ready {
            Ok(Ok(())) => {
                self.shared.ready.store(true, Ordering::SeqCst);
                tracing::info!(
                    bot = %self.bot_id,
                    custom_bot = %manifest.id,
                    "自定义 Bot 子进程已就绪"
                );
                Ok(AdapterSubscription::new(rx))
            }
            Ok(Err(_)) => {
                self.stop_child().await;
                let stderr = stderr_tail(&self.shared).await;
                Err(HbotError::invalid(format!(
                    "自定义 Bot `{}` 在发 ready 前退出；stderr 最后 {} 行：\n{}",
                    manifest.id,
                    stderr.lines().count(),
                    if stderr.is_empty() {
                        "（空）"
                    } else {
                        &stderr
                    }
                )))
            }
            Err(_) => {
                self.stop_child().await;
                let stderr = stderr_tail(&self.shared).await;
                Err(HbotError::invalid(format!(
                    "自定义 Bot `{}` 在 {} ms 内没有发 ready；检查脚本是否先输出 \
                     {{\"type\":\"ready\"}}。stderr 最后 {} 行：\n{}",
                    manifest.id,
                    manifest.ready_timeout_ms,
                    stderr.lines().count(),
                    if stderr.is_empty() {
                        "（空）"
                    } else {
                        &stderr
                    }
                )))
            }
        }
    }

    async fn send(&self, envelope: OutboundEnvelope) -> Result<(), HbotError> {
        let id = envelope.id.to_string();
        let line = protocol::outbound_line(&envelope);
        let (ack_tx, ack_rx) = oneshot::channel::<Result<(), String>>();
        {
            let mut guard = self.shared.process.lock().await;
            let Some(state) = guard.as_mut() else {
                return Err(HbotError::internal(format!(
                    "自定义 Bot `{}` 子进程未启动，出站 {} 无法发送",
                    self.loaded.manifest.id, id
                )));
            };
            let pending = Arc::clone(&state.pending);
            let mut pending = pending.lock().await;
            pending.insert(id.clone(), ack_tx);
            if let Err(error) = write_line(&mut state.stdin, &line).await {
                pending.remove(&id);
                return Err(HbotError::internal(format!(
                    "自定义 Bot `{}` 写 stdin 失败：{error}",
                    self.loaded.manifest.id
                )));
            }
        }

        let timeout = std::time::Duration::from_millis(self.loaded.manifest.send_timeout_ms);
        match tokio::time::timeout(timeout, ack_rx).await {
            Ok(Ok(Ok(()))) => Ok(()),
            Ok(Ok(Err(error))) => Err(HbotError::internal(format!(
                "自定义 Bot `{}` 拒绝了出站 {id}：{error}",
                self.loaded.manifest.id
            ))),
            Ok(Err(_)) => Err(HbotError::internal(format!(
                "自定义 Bot `{}` 在出站 {id} 的等待中退出",
                self.loaded.manifest.id
            ))),
            Err(_) => {
                let guard = self.shared.process.lock().await;
                if let Some(state) = guard.as_ref() {
                    state.pending.lock().await.remove(&id);
                }
                Err(HbotError::internal(format!(
                    "自定义 Bot `{}` 的 outbound_result 超时（{} ms）：出站 {id}",
                    self.loaded.manifest.id, self.loaded.manifest.send_timeout_ms
                )))
            }
        }
    }
}

async fn write_line(stdin: &mut ChildStdin, line: &str) -> std::io::Result<()> {
    stdin.write_all(line.as_bytes()).await?;
    stdin.write_all(b"\n").await?;
    stdin.flush().await
}

async fn read_child(
    bot_id: BotId,
    stdout: tokio::process::ChildStdout,
    tx: mpsc::Sender<PlatformEvent>,
    ready_tx: oneshot::Sender<()>,
    pending: PendingAcks,
    shared: Arc<Shared>,
) {
    let mut ready_tx = Some(ready_tx);
    let mut lines = BufReader::new(stdout).lines();
    loop {
        let line = match lines.next_line().await {
            Ok(Some(line)) => line,
            Ok(None) => break,
            Err(error) => {
                tracing::warn!(bot = %bot_id, "custom_bot: 读 stdout 失败：{error}");
                break;
            }
        };
        match protocol::parse_child_line(&line) {
            Ok(ChildEvent::Ready { name }) => {
                if let Some(sender) = ready_tx.take() {
                    let _ = sender.send(());
                }
                tracing::info!(
                    bot = %bot_id,
                    custom_bot = name.as_deref().unwrap_or("<unnamed>"),
                    "自定义 Bot 发来 ready"
                );
            }
            Ok(ChildEvent::Inbound(event)) => {
                if tx.send(event).await.is_err() {
                    tracing::warn!(bot = %bot_id, "custom_bot: 入站通道已关闭，停止读 stdout");
                    break;
                }
            }
            Ok(ChildEvent::OutboundResult { id, result }) => {
                let mut pending = pending.lock().await;
                if let Some(sender) = pending.remove(&id) {
                    let _ = sender.send(result);
                } else {
                    tracing::warn!(
                        bot = %bot_id,
                        "custom_bot: 收到未知出站 id `{id}` 的 outbound_result"
                    );
                }
            }
            Ok(ChildEvent::Log { level, message }) => {
                tracing::info!(bot = %bot_id, "custom_bot: 子进程日志[{level}] {message}");
            }
            Ok(ChildEvent::Unknown { kind }) => {
                tracing::warn!(bot = %bot_id, "custom_bot: 忽略未知协议消息 `{kind}`");
            }
            Err(error) => {
                tracing::warn!(bot = %bot_id, "custom_bot: 忽略坏协议行：{error}");
            }
        }
    }
    // 没收到 ready 就退出时，drop 让 `subscribe` 的 oneshot 立即失败，而不是等超时。
    drop(ready_tx);
    shared.ready.store(false, Ordering::SeqCst);
    shared.exited.notify_waiters();
}

fn inherited_env_keys() -> &'static [&'static str] {
    #[cfg(windows)]
    {
        &[
            "PATH",
            "SystemRoot",
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
            "TEMP",
            "TMP",
            "PATHEXT",
        ]
    }
    #[cfg(not(windows))]
    {
        &["PATH", "HOME", "LANG", "LC_ALL", "TMPDIR"]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inherited_env_is_a_short_safe_allowlist() {
        let keys = inherited_env_keys();
        assert!(keys.contains(&"PATH"));
        assert!(!keys.contains(&"HBOT_LLM_API_KEY"));
        assert!(
            !keys
                .iter()
                .any(|key| key.contains("SECRET") || key.contains("TOKEN"))
        );
    }

    #[test]
    fn adapter_reports_disconnected_before_subscribe() {
        let loaded = LoadedCustomBot {
            manifest: super::super::manifest::CustomBotManifest {
                id: "demo".to_owned(),
                name: "Demo".to_owned(),
                command: "node".to_owned(),
                args: vec!["bot.mjs".to_owned()],
                env: Default::default(),
                ready_timeout_ms: 5_000,
                send_timeout_ms: 5_000,
            },
            dir: std::env::temp_dir(),
        };
        let adapter = CustomBotAdapter::new(BotId::from_uuid(uuid::Uuid::from_u128(1)), loaded);
        assert_eq!(adapter.id(), super::super::PLATFORM);
        assert_eq!(adapter.health().connected, Some(false));
    }
}
