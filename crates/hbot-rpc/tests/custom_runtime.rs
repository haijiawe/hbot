//! `platform = "custom"` 的端到端回归：真 `bot_start` → 外部 Node 子进程 → 入站 →
//! QuickJS handler → outbox → 子进程 `outbound_result`。
//!
//! 没有 Node 的机器跳过。这里不注入假适配器：走的是生产 `PlatformRouter`、
//! 真 `SandboxHandler` 与真 outbox；Node 脚本只在收到出站时写一个文件，作为"真的发出去了"的证据。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use hbot_adapters::SystemClock;
use hbot_core::BotId;
use hbot_rpc::dto::{Command, Response};
use hbot_rpc::{AppState, Dispatcher, UuidIds};

const BOT_UUID: &str = "33333333-3333-4333-8333-333333333333";
const CUSTOM_ID: &str = "mc";

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("hbot-custom-e2e-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("创建临时目录");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn node_available() -> bool {
    std::process::Command::new("node")
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn bot_id() -> BotId {
    BotId::from_uuid(uuid::Uuid::parse_str(BOT_UUID).expect("bot uuid"))
}

const HANDLER: &str = r#"
import { defineBot, reply } from 'hbot';

export default defineBot({
  async onMessage(ctx) {
    reply(`收到：${ctx.text}`);
  },
});
"#;

const BOT_JSON: &str = r#"{
  "schemaVersion": "hbot.custom-bot/v1",
  "id": "mc",
  "name": "MC 测试",
  "command": "node",
  "args": ["bot.cjs"],
  "readyTimeoutMs": 5000,
  "sendTimeoutMs": 5000
}"#;

const SCRIPT: &str = r#"
const fs = require('node:fs');
const readline = require('node:readline');
const rl = readline.createInterface({ input: process.stdin });
console.log(JSON.stringify({ type: 'ready', name: 'mc' }));
console.log(JSON.stringify({
  type: 'inbound', id: 'mc-1', conversationId: 'guild-1', kind: 'group',
  title: '测试服', senderId: 'Steve', text: '挖到钻石了'
}));
rl.on('line', (line) => {
  const message = JSON.parse(line);
  if (message.type === 'hello') return;
  if (message.type === 'outbound') {
    fs.writeFileSync('outbound.txt', String(message.text));
    console.log(JSON.stringify({ type: 'outbound_result', id: message.id, ok: true }));
    return;
  }
  if (message.type === 'stop') process.exit(0);
});
setInterval(() => {}, 1000);
"#;

async fn wait_for(label: &str, mut condition: impl FnMut() -> bool) {
    for _ in 0..240 {
        if condition() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("等待超时：{label}");
}

fn assert_ok(response: &Response, label: &str) {
    match response {
        Response::Ok { .. } => {}
        Response::Error { error } => panic!("{label} 失败 {}：{}", error.code, error.message),
    }
}

#[tokio::test]
async fn custom_bot_start_reaches_the_external_process_and_acks() {
    if !node_available() {
        eprintln!("跳过：本机没有 node");
        return;
    }
    let dir = TempDir::new("roundtrip");
    let project = dir.path().join("project");
    let data = dir.path().join("data");
    let bot_dir = project.join(".hbot").join("custom-bots").join(CUSTOM_ID);
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::create_dir_all(&bot_dir).unwrap();
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(project.join("src").join("main.ts"), HANDLER).unwrap();
    std::fs::write(
        project.join("bots.json"),
        format!(
            r#"{{"bots":[{{"id":"{BOT_UUID}","platform":"custom","customBot":"{CUSTOM_ID}","name":"MC 测试"}}]}}"#
        ),
    )
    .unwrap();
    std::fs::write(bot_dir.join("bot.json"), BOT_JSON).unwrap();
    std::fs::write(bot_dir.join("bot.cjs"), SCRIPT).unwrap();
    // `pluginNode` 是外部 Node 的显式开关；没有它 custom Bot 必须拒绝启动。
    std::fs::write(data.join("agent.json"), r#"{"pluginNode":"node"}"#).unwrap();

    let state = AppState::open(data.clone(), Arc::new(SystemClock), Arc::new(UuidIds))
        .expect("打开 AppState");
    state.open_project(&project).await.expect("打开项目");
    let state = Arc::new(state);
    let dispatcher = Dispatcher::new().with_state(Arc::clone(&state));

    assert_ok(
        &dispatcher
            .dispatch(Command::BotStart { bot_id: bot_id() })
            .await,
        "bot_start",
    );

    let outbound = bot_dir.join("outbound.txt");
    wait_for("外部进程收到出站", || outbound.exists()).await;
    assert_eq!(
        std::fs::read_to_string(&outbound).unwrap(),
        "收到：挖到钻石了",
        "handler 的 reply 必须经 outbox 到达外部进程"
    );

    assert_ok(
        &dispatcher
            .dispatch(Command::BotStop { bot_id: bot_id() })
            .await,
        "bot_stop",
    );
}

#[tokio::test]
async fn custom_bot_without_plugin_node_is_rejected() {
    let dir = TempDir::new("no-node");
    let project = dir.path().join("project");
    let data = dir.path().join("data");
    let bot_dir = project.join(".hbot").join("custom-bots").join(CUSTOM_ID);
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::create_dir_all(&bot_dir).unwrap();
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(project.join("src").join("main.ts"), HANDLER).unwrap();
    std::fs::write(
        project.join("bots.json"),
        format!(
            r#"{{"bots":[{{"id":"{BOT_UUID}","platform":"custom","customBot":"{CUSTOM_ID}"}}]}}"#
        ),
    )
    .unwrap();
    std::fs::write(bot_dir.join("bot.json"), BOT_JSON).unwrap();
    std::fs::write(bot_dir.join("bot.cjs"), SCRIPT).unwrap();
    // 不写 agent.json：pluginNode 缺失必须报 -32002，而不是偷偷起进程。
    let state =
        AppState::open(data, Arc::new(SystemClock), Arc::new(UuidIds)).expect("打开 AppState");
    state.open_project(&project).await.expect("打开项目");
    let state = Arc::new(state);
    let dispatcher = Dispatcher::new().with_state(Arc::clone(&state));

    match dispatcher
        .dispatch(Command::BotStart { bot_id: bot_id() })
        .await
    {
        Response::Error { error } => {
            assert_eq!(error.code, -32002);
            assert!(error.message.contains("pluginNode"), "{}", error.message);
        }
        Response::Ok { .. } => panic!("缺 pluginNode 不能启动"),
    }
}
