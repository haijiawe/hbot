//! `hbot run`：按项目清单启动任意语言的 Bot 进程。
//!
//! 这里的边界和 `hbot-code` 的 QuickJS 运行时不同：**进程自己负责平台连接与消息循环**，
//! `hbot` 只做三件事——读清单、拉起进程、把退出码带回来。这样 Bot 代码可以是 Python /
//! Go / Rust / Node，Rust 核心不替它实现平台适配器，也不把 Node 变成产品后端。
//!
//! 进程模式目前只接受 `hbot.json` 的：
//!
//! ```json
//! {
//!   "name": "QQbot",
//!   "runtime": {
//!     "kind": "process",
//!     "command": ["python", "bot.py"],
//!     "cwd": ".",
//!     "env": { "BOT_TOKEN": "..." }
//!   }
//! }
//! ```
//!
//! `command` 是 argv 数组，不经过 shell；`cwd` 必须在项目目录内。凭证不要写进
//! `hbot.json`，用 `env` 从外部注入，避免清单入库。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context as _, bail};
use serde::Deserialize;
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::Command;

use crate::Outcome;
use crate::write_line;

const MANIFEST_FILE: &str = "hbot.json";
const PROCESS_KIND: &str = "process";

/// 从 `hbot.json` 读出来的进程启动配置。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessSpec {
    /// 可执行文件或 PATH 里的命令名。
    pub command: String,
    /// 传给可执行文件的参数。
    pub args: Vec<String>,
    /// 已解析为绝对路径的工作目录，保证在项目目录内。
    pub cwd: PathBuf,
    /// 追加到子进程环境里的变量。
    pub env: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize)]
struct ManifestFile {
    #[serde(default)]
    runtime: Option<RuntimeBlock>,
}

#[derive(Debug, Deserialize)]
struct RuntimeBlock {
    kind: String,
    #[serde(default)]
    command: Vec<String>,
    #[serde(default)]
    cwd: Option<PathBuf>,
    #[serde(default)]
    env: BTreeMap<String, String>,
}

/// 读取并校验一个进程型项目。
///
/// # Errors
///
/// 项目目录不存在、`hbot.json` 读不了、没有 `runtime`、`kind` 不是 `process`、
/// `command` 为空，或 `cwd` 逃出项目目录时返回错误。
pub fn load(project_dir: &Path) -> anyhow::Result<ProcessSpec> {
    let root = project_dir
        .canonicalize()
        .with_context(|| format!("项目目录不存在：{}", project_dir.display()))?;
    let manifest_path = root.join(MANIFEST_FILE);
    let raw = std::fs::read_to_string(&manifest_path)
        .with_context(|| format!("读不到 {}", manifest_path.display()))?;
    parse_manifest(&raw, &root)
}

fn parse_manifest(raw: &str, root: &Path) -> anyhow::Result<ProcessSpec> {
    let manifest: ManifestFile =
        serde_json::from_str(raw).context("hbot.json 不是合法 JSON 或字段类型不对")?;
    let runtime = manifest
        .runtime
        .context("hbot.json 没有 runtime；进程型项目必须写 runtime.kind = \"process\"")?;
    if runtime.kind != PROCESS_KIND {
        bail!(
            "hbot run 只支持 runtime.kind = \"process\"，当前是 \"{}\"；TypeScript 项目请用 IDE / serve 的 QuickJS 运行时",
            runtime.kind
        );
    }
    let mut command = runtime.command.into_iter();
    let Some(executable) = command.next().filter(|value| !value.is_empty()) else {
        bail!("runtime.command 不能为空；第一个元素是可执行文件或命令名");
    };
    let args = command.collect();
    let cwd = resolve_cwd(root, runtime.cwd.as_deref())?;
    Ok(ProcessSpec {
        command: executable,
        args,
        cwd,
        env: runtime.env,
    })
}

fn resolve_cwd(root: &Path, cwd: Option<&Path>) -> anyhow::Result<PathBuf> {
    let root = root
        .canonicalize()
        .with_context(|| format!("项目目录不存在：{}", root.display()))?;
    let candidate = match cwd {
        None => root.clone(),
        Some(path) if path.is_absolute() => {
            bail!(
                "runtime.cwd 必须是项目内相对路径，不能是绝对路径：{}",
                path.display()
            )
        }
        Some(path) => root.join(path),
    };
    let resolved = candidate
        .canonicalize()
        .with_context(|| format!("runtime.cwd 不存在：{}", candidate.display()))?;
    if !resolved.starts_with(&root) {
        bail!(
            "runtime.cwd 逃出了项目目录：{}（项目根：{}）",
            resolved.display(),
            root.display()
        );
    }
    if !resolved.is_dir() {
        bail!("runtime.cwd 不是目录：{}", resolved.display());
    }
    Ok(resolved)
}

/// 启动项目进程，等待它退出或收到 Ctrl-C。
///
/// stdout/stderr 直接继承到当前终端；stdout 只保留一行启动 JSON，方便调用方拿 PID。
pub async fn run(project_dir: &Path) -> anyhow::Result<Outcome> {
    let spec = load(project_dir)?;
    let mut command = Command::new(&spec.command);
    command
        .args(&spec.args)
        .current_dir(&spec.cwd)
        .envs(&spec.env)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let mut child = command
        .spawn()
        .with_context(|| format!("启动失败：{}", spec.command))?;
    let pid = child.id().unwrap_or(0);

    let stdout = child.stdout.take().context("拿不到 Bot 的 stdout")?;
    let stderr = child.stderr.take().context("拿不到 Bot 的 stderr")?;
    let stdout_task = tokio::spawn(forward(stdout, "stdout"));
    let stderr_task = tokio::spawn(forward(stderr, "stderr"));

    write_line(&format!("{{\"type\":\"started\",\"pid\":{pid}}}"))?;

    let status = tokio::select! {
        result = child.wait() => result.context("等待 Bot 进程退出失败")?,
        result = tokio::signal::ctrl_c() => {
            result.context("监听 Ctrl-C 失败")?;
            let _ = child.kill().await;
            child.wait().await.context("停止 Bot 进程失败")?
        }
    };

    // 进程退出后管道通常会关；给可能残留的孙进程 2 秒，避免 `hbot run` 卡在读取上。
    let joined = tokio::time::timeout(Duration::from_secs(2), async {
        let _ = stdout_task.await;
        let _ = stderr_task.await;
    })
    .await;
    if joined.is_err() {
        tracing::warn!(pid, "Bot 子进程仍有输出管道未关闭，已放弃等待");
    }

    if status.success() {
        tracing::info!(pid, "Bot 进程已退出（0）");
        Ok(Outcome::Success)
    } else {
        tracing::warn!(pid, code = status.code(), "Bot 进程异常退出");
        Ok(Outcome::Failure)
    }
}

async fn forward<R>(reader: R, stream: &'static str)
where
    R: AsyncRead + Unpin,
{
    let mut lines = BufReader::new(reader).lines();
    loop {
        match lines.next_line().await {
            Ok(Some(line)) => eprintln!("[bot:{stream}] {line}"),
            Ok(None) => return,
            Err(error) => {
                eprintln!("[bot:{stream}] 读取失败：{error}");
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_manifest, resolve_cwd};

    #[test]
    fn parses_process_runtime() {
        let root = std::env::temp_dir();
        let spec = parse_manifest(
            r#"{
              "name": "QQbot",
              "runtime": {
                "kind": "process",
                "command": ["python", "bot.py", "--debug"],
                "env": { "BOT_TOKEN": "x" }
              }
            }"#,
            &root,
        )
        .expect("应能解析");
        assert_eq!(spec.command, "python");
        assert_eq!(spec.args, vec!["bot.py", "--debug"]);
        assert_eq!(spec.cwd, root.canonicalize().expect("临时目录应存在"));
        assert_eq!(spec.env.get("BOT_TOKEN").map(String::as_str), Some("x"));
    }

    #[test]
    fn rejects_quickjs_runtime() {
        let root = std::env::temp_dir();
        let error = parse_manifest(
            r#"{ "runtime": { "kind": "quickjs", "entry": "src/main.ts" } }"#,
            &root,
        )
        .expect_err("quickjs 应被拒绝");
        assert!(error.to_string().contains("只支持 runtime.kind"));
    }

    #[test]
    fn rejects_empty_command() {
        let root = std::env::temp_dir();
        let error = parse_manifest(
            r#"{ "runtime": { "kind": "process", "command": [] } }"#,
            &root,
        )
        .expect_err("空 command 应被拒绝");
        assert!(error.to_string().contains("command 不能为空"));
    }

    #[test]
    fn rejects_absolute_cwd() {
        let root = std::env::temp_dir();
        let error = parse_manifest(
            r#"{ "runtime": { "kind": "process", "command": ["python"], "cwd": "C:\\" } }"#,
            &root,
        )
        .expect_err("绝对 cwd 应被拒绝");
        assert!(error.to_string().contains("相对路径"));
    }

    #[test]
    fn cwd_cannot_escape_project() {
        let root = std::env::temp_dir();
        let error = resolve_cwd(&root, Some(std::path::Path::new(".."))).expect_err(".. 应被拒绝");
        assert!(error.to_string().contains("逃出了项目目录"));
    }
}
