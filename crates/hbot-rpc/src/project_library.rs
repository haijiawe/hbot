//! `projects/` 项目库：扫描项目文件夹，启动/停止进程型 Bot。
//!
//! 这是桌面端和 CLI 共用的“项目库”边界：**不打开项目、不编译代码、不碰平台适配器**，
//! 只把 `projects/<id>/hbot.json` 当成一份启动清单。`runtime.kind = "process"` 的子进程
//! 由这里拉起/收掉；QuickJS 项目由桌面命令转成核心 `Command::ProjectOpen` + `Command::BotStart`
//! （`stop` 走 `BotStop`），这里只负责 `bots.json` 的 bot id 解析和在线状态投影。

use std::collections::{HashMap, HashSet};
use std::fs::OpenOptions;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

use anyhow::{Context as _, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const MANIFEST_FILE: &str = "hbot.json";
const BOTS_FILE: &str = "bots.json";

/// 项目库里的一个项目（给 UI 的只读快照）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectEntry {
    /// 文件夹名，也是项目库里的稳定 ID。
    pub id: String,
    /// `hbot.json` 的 `name`，没写时退回文件夹名。
    pub name: String,
    /// 项目根绝对路径。
    pub path: String,
    /// `process` / `quickjs` / `unknown`。
    pub runtime: String,
    /// Bot 代码语言：`python` / `node` / `go` / `rust` / `typescript` / `other`。
    ///
    /// 只做展示与筛选，不参与启动判据；真正的启动命令仍以 `runtime.command` 为准。
    pub language: String,
    /// `online` / `offline`。
    pub status: String,
    /// 进程型项目运行中的 PID。
    pub pid: Option<u32>,
    /// 启动命令预览（进程型项目）。
    pub command: Option<String>,
    /// `hbot.json` 的 `platform.kind`。
    pub platform: Option<String>,
    /// `bots.json` 里的 Bot 数量。
    pub bots: usize,
    /// 进程型项目追加写入的日志路径。
    pub log_path: Option<String>,
}

/// 新建项目请求（桌面端“新建项目”与 CLI 共用）。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateProjectRequest {
    /// 项目名，同时用于显示和推导文件夹名；允许中文、字母、数字、`-_.`。
    pub name: String,
    /// `quickjs`：Rust 宿主内运行的 TS Bot；`process`：任意语言的可执行程序。
    pub kind: String,
    /// 进程型项目的语言：`python` / `node` / `go`。QuickJS 项目忽略。
    #[serde(default)]
    pub language: Option<String>,
}

/// 项目库状态：根目录 + 当前由桌面端拉起的子进程。
pub struct ProjectLibrary {
    root: std::path::PathBuf,
    children: Mutex<HashMap<String, Child>>,
    /// 由 Rust 宿主内启动、当前登记为在线的 QuickJS 项目。
    ///
    /// QuickJS 没有子进程 PID；这里只记录“本进程里由项目库启动且还没停止”的项目，
    /// 桌面重启后自然清空。真正的运行态仍是核心 `BotRegistry` 的事实，这个集合只用于
    /// 项目库列表的状态投影。
    active_quickjs: Mutex<HashSet<String>>,
}

impl ProjectLibrary {
    /// 用 `<root>/projects` 建一个项目库；目录不存在时 catalog 返回空数组。
    #[must_use]
    pub fn new(root: std::path::PathBuf) -> Self {
        Self {
            root,
            children: Mutex::new(HashMap::new()),
            active_quickjs: Mutex::new(HashSet::new()),
        }
    }

    /// 项目库根目录。
    #[must_use]
    pub fn root(&self) -> &std::path::Path {
        &self.root
    }

    /// 扫描所有带 `hbot.json` 的项目文件夹。
    ///
    /// 子进程已经退出的项目会在这里清掉，状态回到 `offline`。
    pub fn catalog(&self) -> anyhow::Result<Vec<ProjectEntry>> {
        let mut children = self
            .children
            .lock()
            .map_err(|_| anyhow::anyhow!("项目库锁被 poisoned"))?;
        let active_quickjs = self
            .active_quickjs
            .lock()
            .map_err(|_| anyhow::anyhow!("QuickJS 运行表锁被 poisoned"))?;
        let mut entries = Vec::new();
        let Ok(read_dir) = std::fs::read_dir(&self.root) else {
            return Ok(entries);
        };
        for item in read_dir.flatten() {
            let path = item.path();
            if !path.is_dir() {
                continue;
            }
            let manifest_path = path.join(MANIFEST_FILE);
            if !manifest_path.is_file() {
                continue;
            }
            let Some(id) = item.file_name().to_str().map(ToOwned::to_owned) else {
                continue;
            };
            let Ok(manifest) = read_json(&manifest_path) else {
                continue;
            };
            let name = manifest
                .get("name")
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .unwrap_or(&id)
                .to_owned();
            let runtime = manifest
                .pointer("/runtime/kind")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| {
                    if manifest.get("entry").is_some() {
                        "quickjs".to_owned()
                    } else {
                        "unknown".to_owned()
                    }
                });
            let platform = manifest
                .pointer("/platform/kind")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned);
            let process = process_command(&manifest);
            let command = process.as_ref().map(|(command, _)| command.join(" "));
            let language = project_language(
                &runtime,
                process.as_ref().map(|(command, _)| command.as_slice()),
            );
            let bots = read_json(&path.join(BOTS_FILE))
                .ok()
                .and_then(|value| value.get("bots").and_then(Value::as_array).map(Vec::len))
                .unwrap_or(0);
            let is_quickjs = runtime == "quickjs";

            let (status, pid) = if active_quickjs.contains(&id) {
                ("online".to_owned(), None)
            } else {
                match children.get_mut(&id) {
                    Some(child) => match child.try_wait() {
                        Ok(None) => ("online".to_owned(), child.id().into()),
                        Ok(Some(_)) | Err(_) => {
                            children.remove(&id);
                            ("offline".to_owned(), None)
                        }
                    },
                    None => ("offline".to_owned(), None),
                }
            };

            entries.push(ProjectEntry {
                id: id.clone(),
                name,
                path: path.display().to_string(),
                runtime,
                language,
                status,
                pid,
                command,
                platform,
                bots,
                log_path: (!is_quickjs).then(|| log_path(&self.root, &id).display().to_string()),
            });
        }
        entries.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(entries)
    }

    /// 拉起一个进程型项目。
    ///
    /// 只接受 `runtime.kind = "process"`；QuickJS 项目请走 `ProjectOpen` + `BotStart`。
    pub fn start(&self, id: &str) -> anyhow::Result<ProjectEntry> {
        let project_dir = self.project_dir(id)?;
        let project_dir = project_dir
            .canonicalize()
            .with_context(|| format!("项目目录不存在：{}", project_dir.display()))?;
        let manifest_path = project_dir.join(MANIFEST_FILE);
        let manifest = read_json(&manifest_path)
            .with_context(|| format!("读不到 {}", manifest_path.display()))?;
        let (command, cwd) = process_command(&manifest)
            .with_context(|| format!("项目 {id} 没有可用的 runtime.command"))?;
        let cwd = project_dir
            .join(cwd)
            .canonicalize()
            .with_context(|| format!("runtime.cwd 不存在：{}", project_dir.display()))?;
        if !cwd.starts_with(&project_dir) {
            bail!("runtime.cwd 逃出了项目目录：{}", cwd.display());
        }
        if !cwd.is_dir() {
            bail!("runtime.cwd 不是目录：{}", cwd.display());
        }

        let mut children = self
            .children
            .lock()
            .map_err(|_| anyhow::anyhow!("项目库锁被 poisoned"))?;
        if let Some(child) = children.get_mut(id) {
            if child.try_wait().ok().flatten().is_none() {
                bail!("项目 {id} 已经在运行（PID {}）", child.id());
            }
            children.remove(id);
        }

        let log = log_path(&self.root, id);
        if let Some(parent) = log.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("建日志目录失败：{}", parent.display()))?;
        }
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log)
            .with_context(|| format!("打开日志失败：{}", log.display()))?;
        let stderr = file.try_clone().context("复制日志句柄失败")?;

        let mut command_line = Command::new(&command[0]);
        command_line
            .args(&command[1..])
            .current_dir(&cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::from(file))
            .stderr(Stdio::from(stderr));
        if let Some(env) = manifest.pointer("/runtime/env").and_then(Value::as_object) {
            for (key, value) in env {
                if let Some(value) = value.as_str() {
                    command_line.env(key, value);
                }
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command_line.creation_flags(CREATE_NO_WINDOW);
        }

        let child = command_line
            .spawn()
            .with_context(|| format!("启动失败：{}", command.join(" ")))?;
        let pid = child.id();
        children.insert(id.to_owned(), child);
        drop(children);

        let mut entry = self
            .catalog()?
            .into_iter()
            .find(|entry| entry.id == id)
            .with_context(|| format!("项目 {id} 启动后不在项目库里"))?;
        entry.pid = Some(pid);
        entry.status = "online".to_owned();
        entry.log_path = Some(log.display().to_string());
        Ok(entry)
    }

    /// 停止一个由本库拉起的项目进程（按进程树收，Windows 上不留孙进程）。
    pub fn stop(&self, id: &str) -> anyhow::Result<ProjectEntry> {
        let mut children = self
            .children
            .lock()
            .map_err(|_| anyhow::anyhow!("项目库锁被 poisoned"))?;
        let Some(child) = children.remove(id) else {
            drop(children);
            return self
                .catalog()?
                .into_iter()
                .find(|entry| entry.id == id)
                .with_context(|| format!("项目 {id} 不在项目库里"));
        };
        let pid = child.id();
        drop(children);
        taskkill(pid);
        let entry = self
            .catalog()?
            .into_iter()
            .find(|entry| entry.id == id)
            .with_context(|| format!("项目 {id} 停止后不在项目库里"))?;
        Ok(entry)
    }

    /// 在项目库里新建一个真实可启动的项目。
    ///
    /// - `quickjs`：调用 Rust 的 `hbot_code::manifest::scaffold`，生成带 `hbot.json` /
    ///   `src/main.ts` / `hbot.d.ts` 的完整 QuickJS 项目；
    /// - `process`：生成 `hbot.json` 和对应语言的启动骨架（Python / Node / Go），
    ///   只写清单与骨架文件，不假装已经接上某个平台。
    ///
    /// 已存在的文件夹**整次拒绝**，不做合并：半生成的项目比拒绝更难收拾。
    pub fn create(&self, request: CreateProjectRequest) -> anyhow::Result<ProjectEntry> {
        let id = project_id(&request.name)?;
        let display_name = request.name.trim().to_owned();
        let dir = self.root.join(&id);
        if dir.exists() {
            bail!("项目已存在：{}", dir.display());
        }
        std::fs::create_dir_all(&self.root)
            .with_context(|| format!("创建项目库目录失败：{}", self.root.display()))?;

        match request.kind.as_str() {
            "quickjs" => {
                let result = (|| -> anyhow::Result<()> {
                    hbot_code::manifest::scaffold(&dir, &display_name)
                        .map_err(|error| anyhow::anyhow!("生成 QuickJS 项目失败：{error}"))?;
                    write_quickjs_bots(&dir, &display_name)?;
                    Ok(())
                })();
                if let Err(error) = result {
                    if dir.exists() {
                        if let Err(cleanup) = std::fs::remove_dir_all(&dir) {
                            tracing::warn!(path = %dir.display(), %cleanup, "创建 QuickJS 项目失败后回滚目录失败");
                        }
                    }
                    return Err(error);
                }
            }
            "process" => {
                let language = request.language.as_deref().unwrap_or("python");
                create_process_project(&dir, &display_name, language)?;
            }
            other => bail!("未知项目类型：{other}（只支持 quickjs / process）"),
        }

        self.catalog()?
            .into_iter()
            .find(|entry| entry.id == id)
            .with_context(|| format!("项目 {id} 创建后不在项目库里"))
    }

    /// 读 QuickJS 项目在 `bots.json` 里声明的第一个 Bot ID。
    ///
    /// 项目库不猜配置：没有 `bots.json`、没有 `bots` 数组、第一条没有合法 `id` 时都明确报错，
    /// 由 UI 展示“先配置平台”，而不是悄悄建一个连不上的 Bot。
    pub fn quickjs_bot_id(&self, id: &str) -> anyhow::Result<String> {
        let project_dir = self.project_dir(id)?;
        let path = project_dir.join(BOTS_FILE);
        let value = read_json(&path)
            .with_context(|| format!("QuickJS 项目 {id} 缺少可启动的 {}", path.display()))?;
        let bot_id = value
            .get("bots")
            .and_then(Value::as_array)
            .and_then(|bots| bots.first())
            .and_then(|bot| bot.get("id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .with_context(|| {
                format!("QuickJS 项目 {id} 的 bots.json 里没有 bots[0].id；先声明一个 Bot 再启动")
            })?;
        Ok(bot_id.to_owned())
    }

    /// 登记一个 QuickJS 项目为本进程内在线（由桌面命令在 `BotStart` 成功后调用）。
    pub fn mark_quickjs_online(&self, id: &str) -> anyhow::Result<()> {
        let mut active = self
            .active_quickjs
            .lock()
            .map_err(|_| anyhow::anyhow!("QuickJS 运行表锁被 poisoned"))?;
        active.insert(id.to_owned());
        Ok(())
    }

    /// 取消 QuickJS 项目的在线登记（`BotStop` 成功后调用）。
    pub fn mark_quickjs_offline(&self, id: &str) -> anyhow::Result<()> {
        let mut active = self
            .active_quickjs
            .lock()
            .map_err(|_| anyhow::anyhow!("QuickJS 运行表锁被 poisoned"))?;
        active.remove(id);
        Ok(())
    }

    fn project_dir(&self, id: &str) -> anyhow::Result<std::path::PathBuf> {
        if id.is_empty() || id.contains(['/', '\\']) {
            bail!("非法项目 id：{id}");
        }
        let path = self.root.join(id);
        if !path.is_dir() {
            bail!("项目不存在：{id}");
        }
        Ok(path)
    }

    /// 读项目日志的末尾若干行。只读项目库自己的 `.hbot/run/<id>.log`，不跟随 `id` 里的路径。
    ///
    /// 只从文件尾部读一小段，避免一个跑了很久的 Bot 把整个日志文件拉进内存；从中间截断时
    /// 丢掉第一行，避免 UI 看到一个半行。
    pub fn log_tail(&self, id: &str, lines: usize) -> anyhow::Result<String> {
        let project_dir = self.project_dir(id)?;
        let log = log_path(&self.root, id);
        if !log.is_file() {
            return Ok(String::new());
        }
        let lines = lines.clamp(1, 2_000);
        let max_bytes = u64::try_from(lines)
            .unwrap_or(2_000)
            .saturating_mul(256)
            .max(4_096);
        let mut file = std::fs::File::open(&log)
            .with_context(|| format!("打开日志失败：{}", log.display()))?;
        let length = file
            .metadata()
            .with_context(|| format!("读取日志元信息失败：{}", log.display()))?
            .len();
        let start = length.saturating_sub(max_bytes);
        file.seek(SeekFrom::Start(start))
            .with_context(|| format!("定位日志失败：{}", log.display()))?;
        let mut raw = String::new();
        file.read_to_string(&mut raw)
            .with_context(|| format!("读取日志失败：{}", project_dir.display()))?;
        if start > 0 {
            if let Some((_, rest)) = raw.split_once('\n') {
                raw = rest.to_owned();
            }
        }
        let mut tail: Vec<&str> = raw.lines().rev().take(lines).collect();
        tail.reverse();
        Ok(tail.join("\n"))
    }
}

/// 把用户输入的项目名变成安全的文件夹名。
///
/// 不做音译：中文名保留（Windows / macOS / Linux 的文件系统都支持），但拒绝路径
/// 分隔符、Windows 保留名、控制字符和首尾的点/横线。显示名与文件夹名可以不同：
/// `hbot.json` 里仍写用户输入的原文。
fn project_id(name: &str) -> anyhow::Result<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        bail!("项目名不能为空");
    }
    let mut id = String::new();
    for ch in trimmed.chars() {
        if ch.is_whitespace() {
            if !id.ends_with('-') {
                id.push('-');
            }
        } else if ch.is_alphanumeric() || matches!(ch, '-' | '_' | '.') {
            id.push(ch);
        } else {
            bail!("项目名只能包含文字、数字、空格、`-`、`_`、`.`；收到 `{ch}`");
        }
    }
    let id = id.trim_matches(|c| c == '-' || c == '.').to_owned();
    if id.is_empty() {
        bail!("项目名去掉符号后为空");
    }
    if id.chars().count() > 64 {
        bail!("项目名过长（最多 64 个字符）");
    }
    let upper = id.to_ascii_uppercase();
    let stem = upper.split('.').next().unwrap_or(upper.as_str());
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&stem)
        || (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem
                .chars()
                .nth(3)
                .is_some_and(|digit| ('1'..='9').contains(&digit))
            && stem.chars().count() == 4;
    if reserved {
        bail!("项目名 `{id}` 是 Windows 保留名，请换一个");
    }
    Ok(id)
}

fn write_quickjs_bots(dir: &std::path::Path, name: &str) -> anyhow::Result<()> {
    let path = dir.join(BOTS_FILE);
    if path.exists() {
        return Ok(());
    }
    let manifest = read_json(&dir.join(MANIFEST_FILE))?;
    let platform = manifest
        .pointer("/platform/kind")
        .and_then(Value::as_str)
        .unwrap_or("onebot11");
    let url = manifest
        .pointer("/platform/ws")
        .and_then(Value::as_str)
        .unwrap_or("ws://127.0.0.1:3001");
    let bot_id = uuid::Uuid::new_v4();
    let payload = json!({
        "_说明": "这个文件是 bot 连接配置。改 url / token 后，在项目库点启动。",
        "bots": [{
            "id": bot_id.to_string(),
            "url": url,
            "token": "",
            "selfId": 0,
            "name": name,
            "platform": platform
        }]
    });
    let mut text =
        serde_json::to_string_pretty(&payload).context("序列化 QuickJS bots.json 失败")?;
    text.push('\n');
    std::fs::write(&path, text).with_context(|| format!("写 {} 失败", path.display()))
}

fn create_process_project(dir: &std::path::Path, name: &str, language: &str) -> anyhow::Result<()> {
    let (command, file, contents) = match language {
        "python" => (vec!["python", "bot.py"], "bot.py", PYTHON_BOT.to_owned()),
        "node" => (vec!["node", "bot.mjs"], "bot.mjs", NODE_BOT.to_owned()),
        "go" => (vec!["go", "run", "main.go"], "main.go", GO_BOT.to_owned()),
        other => bail!("进程型项目只支持 python / node / go；收到 `{other}`"),
    };

    std::fs::create_dir(dir).with_context(|| format!("创建项目目录失败：{}", dir.display()))?;
    let result = (|| -> anyhow::Result<()> {
        let manifest = json!({
            "name": name,
            "runtime": {
                "kind": "process",
                "command": command,
                "cwd": "."
            },
            "platform": { "kind": "custom" }
        });
        let mut text = serde_json::to_string_pretty(&manifest).context("序列化进程项目清单失败")?;
        text.push('\n');
        std::fs::write(dir.join(MANIFEST_FILE), text)
            .with_context(|| format!("写 {} 失败", dir.join(MANIFEST_FILE).display()))?;
        std::fs::write(dir.join(file), contents)
            .with_context(|| format!("写 {} 失败", dir.join(file).display()))?;
        Ok(())
    })();
    if let Err(error) = result {
        if let Err(cleanup) = std::fs::remove_dir_all(dir) {
            tracing::warn!(path = %dir.display(), %cleanup, "创建进程项目失败后回滚目录失败");
        }
        return Err(error);
    }
    Ok(())
}

const PYTHON_BOT: &str = r#"#!/usr/bin/env python3
"""BotDeck 进程型 Bot 骨架（Python）。

Rust 宿主只负责拉起这个进程；平台连接、消息处理都在这里。
把下面的心跳循环换成你的 OneBot / QQ / 其他平台 SDK 即可。
"""
import signal
import time

running = True


def stop(_signum, _frame):
    global running
    running = False


signal.signal(signal.SIGINT, stop)
signal.signal(signal.SIGTERM, stop)
print("[bot] started (python skeleton)", flush=True)
while running:
    print("[bot] heartbeat", flush=True)
    time.sleep(2)
print("[bot] stopped", flush=True)
"#;

const NODE_BOT: &str = r#"// BotDeck 进程型 Bot 骨架（Node）。
// Rust 宿主只负责拉起这个进程；平台连接、消息处理都在这里。
// 把下面的心跳循环换成你的平台 SDK 即可。

let running = true
process.on('SIGINT', () => { running = false })
process.on('SIGTERM', () => { running = false })
console.log('[bot] started (node skeleton)')
const timer = setInterval(() => {
  if (!running) {
    clearInterval(timer)
    console.log('[bot] stopped')
    return
  }
  console.log('[bot] heartbeat')
}, 2000)
"#;

const GO_BOT: &str = r#"// BotDeck 进程型 Bot 骨架（Go）。
// Rust 宿主只负责拉起这个进程；平台连接、消息处理都在这里。
package main

import (
	"fmt"
	"time"
)

func main() {
	fmt.Println("[bot] started (go skeleton)")
	for {
		fmt.Println("[bot] heartbeat")
		time.Sleep(2 * time.Second)
	}
}
"#;

fn read_json(path: &std::path::Path) -> anyhow::Result<Value> {
    let raw =
        std::fs::read_to_string(path).with_context(|| format!("读不到 {}", path.display()))?;
    serde_json::from_str(&raw).with_context(|| format!("{} 不是合法 JSON", path.display()))
}

fn process_command(manifest: &Value) -> Option<(Vec<String>, String)> {
    if manifest.pointer("/runtime/kind").and_then(Value::as_str) != Some("process") {
        return None;
    }
    let command: Vec<String> = manifest
        .pointer("/runtime/command")
        .and_then(Value::as_array)?
        .iter()
        .filter_map(Value::as_str)
        .map(ToOwned::to_owned)
        .collect();
    if command.is_empty() {
        return None;
    }
    let cwd = manifest
        .pointer("/runtime/cwd")
        .and_then(Value::as_str)
        .unwrap_or(".")
        .to_owned();
    Some((command, cwd))
}

fn project_language(runtime: &str, command: Option<&[String]>) -> String {
    if runtime == "quickjs" {
        return "typescript".to_owned();
    }
    if runtime != "process" {
        return "unknown".to_owned();
    }
    let Some(command) = command.and_then(|command| command.first()) else {
        return "other".to_owned();
    };
    let name = command
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(command)
        .trim_end_matches(".exe")
        .to_ascii_lowercase();
    match name.as_str() {
        "python" | "python3" | "py" => "python",
        "node" | "nodejs" | "bun" | "deno" | "tsx" | "ts-node" => "node",
        "go" => "go",
        "cargo" | "rustc" => "rust",
        _ => "other",
    }
    .to_owned()
}

fn log_path(root: &std::path::Path, id: &str) -> std::path::PathBuf {
    root.join(".hbot").join("run").join(format!("{id}.log"))
}

fn taskkill(pid: u32) {
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

#[cfg(test)]
mod tests {
    use super::{
        CreateProjectRequest, ProjectLibrary, process_command, project_id, project_language,
    };
    use serde_json::json;

    #[test]
    fn project_id_rejects_paths_and_reserved_names() {
        assert_eq!(project_id("我的 Bot").expect("中文与空格"), "我的-Bot");
        assert_eq!(project_id("demo_1").expect("普通"), "demo_1");
        assert!(project_id("../x").is_err());
        assert!(project_id("a/b").is_err());
        assert!(project_id("CON").is_err());
        assert!(project_id("CON.txt").is_err());
        assert!(project_id("com3").is_err());
        assert!(project_id("   ").is_err());
        assert!(project_id("...").is_err());
    }

    #[test]
    fn create_process_project_writes_manifest_and_skeleton() {
        let root = std::env::temp_dir().join(format!("hbot-create-{}", uuid::Uuid::new_v4()));
        let library = ProjectLibrary::new(root.clone());
        let entry = library
            .create(CreateProjectRequest {
                name: "进程骨架".to_owned(),
                kind: "process".to_owned(),
                language: Some("node".to_owned()),
            })
            .expect("创建进程项目");
        assert_eq!(entry.runtime, "process");
        assert_eq!(entry.language, "node");
        assert!(root.join(&entry.id).join("hbot.json").is_file());
        assert!(root.join(&entry.id).join("bot.mjs").is_file());
        assert_eq!(entry.command.as_deref(), Some("node bot.mjs"));

        let error = library
            .create(CreateProjectRequest {
                name: "进程骨架".to_owned(),
                kind: "process".to_owned(),
                language: Some("node".to_owned()),
            })
            .expect_err("同名项目必须拒绝");
        assert!(format!("{error:#}").contains("已存在"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn create_quickjs_project_uses_rust_scaffold() {
        let root = std::env::temp_dir().join(format!("hbot-create-{}", uuid::Uuid::new_v4()));
        let library = ProjectLibrary::new(root.clone());
        let entry = library
            .create(CreateProjectRequest {
                name: "quick-start".to_owned(),
                kind: "quickjs".to_owned(),
                language: None,
            })
            .expect("创建 QuickJS 项目");
        assert_eq!(entry.runtime, "quickjs");
        assert_eq!(entry.language, "typescript");
        assert!(root.join(&entry.id).join("src").join("main.ts").is_file());
        assert!(root.join(&entry.id).join("hbot.d.ts").is_file());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn quickjs_project_has_a_real_bot_id_and_can_be_marked_online() {
        let root = std::env::temp_dir().join(format!("hbot-create-{}", uuid::Uuid::new_v4()));
        let library = ProjectLibrary::new(root.clone());
        let entry = library
            .create(CreateProjectRequest {
                name: "quick-run".to_owned(),
                kind: "quickjs".to_owned(),
                language: None,
            })
            .expect("创建 QuickJS 项目");
        assert!(
            root.join(&entry.id).join("bots.json").is_file(),
            "QuickJS 新项目必须生成 bots.json，否则启动时只能报缺配置"
        );
        assert_eq!(entry.log_path, None, "QuickJS 日志不是进程日志文件");

        let bot_id = library.quickjs_bot_id(&entry.id).expect("读 bot id");
        let parsed: uuid::Uuid = bot_id.parse().expect("bots.json 的 id 必须是 UUID");
        assert_eq!(parsed.to_string(), bot_id);

        library.mark_quickjs_online(&entry.id).expect("标记在线");
        let online = library.catalog().expect("catalog");
        assert_eq!(
            online
                .iter()
                .find(|item| item.id == entry.id)
                .expect("项目还在")
                .status,
            "online"
        );
        library.mark_quickjs_offline(&entry.id).expect("标记离线");
        let offline = library.catalog().expect("catalog");
        assert_eq!(
            offline
                .iter()
                .find(|item| item.id == entry.id)
                .expect("项目还在")
                .status,
            "offline"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn catalog_reads_projects_and_counts_bots() {
        let root = std::env::temp_dir().join(format!("hbot-projects-{}", uuid::Uuid::new_v4()));
        let project = root.join("qq-bot");
        std::fs::create_dir_all(&project).expect("建目录");
        std::fs::write(
            project.join("hbot.json"),
            r#"{"name":"QQ 机器人","runtime":{"kind":"process","command":["python","bot.py"]},"platform":{"kind":"onebot11"}}"#,
        )
        .expect("写 hbot.json");
        std::fs::write(
            project.join("bots.json"),
            r#"{"bots":[{"id":"1"},{"id":"2"}]}"#,
        )
        .expect("写 bots.json");
        let library = ProjectLibrary::new(root.clone());
        let entries = library.catalog().expect("catalog");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "QQ 机器人");
        assert_eq!(entries[0].runtime, "process");
        assert_eq!(entries[0].language, "python");
        assert_eq!(entries[0].bots, 2);
        assert_eq!(entries[0].status, "offline");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn process_command_requires_process_kind() {
        assert!(process_command(&json!({"entry":"src/main.ts"})).is_none());
        assert!(process_command(&json!({"runtime":{"kind":"quickjs","command":["x"]}})).is_none());
        assert!(process_command(&json!({"runtime":{"kind":"process","command":[]}})).is_none());
        assert_eq!(
            process_command(&json!({"runtime":{"kind":"process","command":["python","bot.py"]}})),
            Some((
                vec!["python".to_owned(), "bot.py".to_owned()],
                ".".to_owned()
            ))
        );
    }

    #[test]
    fn project_language_is_inferred_from_runtime_and_command() {
        let python = vec!["python".to_owned(), "bot.py".to_owned()];
        assert_eq!(project_language("quickjs", None), "typescript");
        assert_eq!(project_language("process", Some(&python)), "python");
        assert_eq!(
            project_language("process", Some(&["node".to_owned(), "bot.mjs".to_owned()])),
            "node"
        );
        assert_eq!(
            project_language("process", Some(&["go".to_owned(), "run".to_owned()])),
            "go"
        );
        assert_eq!(
            project_language("process", Some(&["cargo".to_owned(), "run".to_owned()])),
            "rust"
        );
        assert_eq!(
            project_language("process", Some(&["C:/tools/python.exe".to_owned()])),
            "python"
        );
        assert_eq!(project_language("process", None), "other");
    }

    #[test]
    fn log_tail_returns_last_lines_only() {
        let root = std::env::temp_dir().join(format!("hbot-projects-{}", uuid::Uuid::new_v4()));
        let project = root.join("demo");
        std::fs::create_dir_all(&project).expect("建目录");
        std::fs::write(
            project.join("hbot.json"),
            r#"{"name":"进程示例","runtime":{"kind":"process","command":["python","bot.py"]}}"#,
        )
        .expect("写 hbot.json");
        let log = root.join(".hbot").join("run").join("demo.log");
        std::fs::create_dir_all(log.parent().expect("日志目录")).expect("建日志目录");
        std::fs::write(&log, "old\nline-1\nline-2\nline-3\n").expect("写日志");
        let library = ProjectLibrary::new(root.clone());
        let tail = library.log_tail("demo", 2).expect("读日志");
        assert_eq!(tail, "line-2\nline-3");
        assert_eq!(
            library.log_tail("demo", 10).expect("读全部"),
            "old\nline-1\nline-2\nline-3"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn start_and_stop_process_project() {
        if std::process::Command::new("python")
            .arg("--version")
            .output()
            .is_err()
        {
            return;
        }
        let root = std::env::temp_dir().join(format!("hbot-projects-{}", uuid::Uuid::new_v4()));
        let project = root.join("demo");
        std::fs::create_dir_all(&project).expect("建目录");
        std::fs::write(
            project.join("hbot.json"),
            r#"{"name":"进程示例","runtime":{"kind":"process","command":["python","-c","import time; time.sleep(30)"]}}"#,
        )
        .expect("写 hbot.json");
        let library = ProjectLibrary::new(root.clone());
        let started = library.start("demo").expect("启动");
        assert_eq!(started.status, "online");
        assert!(started.pid.is_some());
        let stopped = library.stop("demo").expect("停止");
        assert_eq!(stopped.status, "offline");
        assert!(stopped.pid.is_none());
        let _ = std::fs::remove_dir_all(root);
    }
}
