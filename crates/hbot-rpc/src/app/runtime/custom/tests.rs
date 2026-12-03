//! `custom` 平台的进程级回归：真起一个 Node 子进程，走 ready / inbound / outbound_result。
//!
//! 没有 Node 的机器上跳过（`node --version` 失败），不让 CI 因为缺一个可选运行时变红。

use std::path::PathBuf;
use std::time::Duration;

use hbot_bot::{BotAdapter, ConversationRef};
use hbot_core::{BotId, ConversationId, ConversationKind, OutboundId};
use uuid::Uuid;

use super::manifest::{DIR, MANIFEST_FILE};
use super::protocol;

fn node_available() -> bool {
    std::process::Command::new("node")
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn temp_project(name: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("hbot-custom-adapter-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join(DIR).join("mc")).unwrap();
    root
}

fn write_bot(root: &std::path::Path, script: &str) {
    std::fs::write(
        root.join(DIR).join("mc").join(MANIFEST_FILE),
        r#"{
          "schemaVersion": "hbot.custom-bot/v1",
          "id": "mc",
          "name": "Demo 测试",
          "command": "node",
          "args": ["bot.cjs"],
          "readyTimeoutMs": 5000,
          "sendTimeoutMs": 5000
        }"#,
    )
    .unwrap();
    std::fs::write(root.join(DIR).join("mc").join("bot.cjs"), script).unwrap();
}

const SCRIPT: &str = r#"
const readline = require('node:readline');
const rl = readline.createInterface({ input: process.stdin });
console.log(JSON.stringify({ type: 'ready', name: 'mc-test' }));
console.log(JSON.stringify({
  type: 'inbound', id: 'mc-1', conversationId: 'guild-1', kind: 'group',
  title: '测试服', senderId: 'Steve', text: '挖到钻石了'
}));
rl.on('line', (line) => {
  const message = JSON.parse(line);
  if (message.type === 'hello') return;
  if (message.type === 'outbound') {
    console.log(JSON.stringify({ type: 'outbound_result', id: message.id, ok: true }));
    return;
  }
  if (message.type === 'stop') process.exit(0);
});
setInterval(() => {}, 1000);
"#;

#[tokio::test]
async fn node_child_can_emit_inbound_and_ack_outbound() {
    if !node_available() {
        eprintln!("跳过：本机没有 node");
        return;
    }
    let root = temp_project("roundtrip");
    write_bot(&root, SCRIPT);
    let loaded = super::manifest::load(&root, "mc", Some("node")).unwrap();
    let bot_id = BotId::from_uuid(Uuid::from_u128(1));
    let adapter = super::CustomBotAdapter::new(bot_id, loaded);
    let mut subscription = adapter.subscribe().await.unwrap();

    let event = tokio::time::timeout(Duration::from_secs(2), subscription.events.recv())
        .await
        .expect("2 秒内应收到入站")
        .expect("入站通道不应关闭");
    assert_eq!(event.external_id, "mc-1");
    assert_eq!(event.conversation.external_id, "guild-1");
    assert_eq!(event.conversation.kind, ConversationKind::Group);
    assert_eq!(event.payload["text"], "挖到钻石了");

    let envelope = hbot_bot::OutboundEnvelope {
        id: OutboundId::from_uuid(Uuid::from_u128(2)),
        bot_id,
        conversation_id: ConversationId::from_uuid(Uuid::from_u128(3)),
        conversation: ConversationRef::new("guild-1", ConversationKind::Group),
        text: "收到".to_owned(),
        reply_to: None,
        attachment: None,
        keyboard: None,
        attempts: 1,
    };
    adapter.send(envelope).await.unwrap();

    drop(subscription);
    // 订阅关闭后清理任务会发 stop / kill；等它退出再删目录，顺带验证没有孤儿进程。
    tokio::time::sleep(Duration::from_millis(500)).await;
    std::fs::remove_dir_all(&root).unwrap();
}

#[tokio::test]
async fn missing_ready_fails_within_the_declared_timeout() {
    if !node_available() {
        eprintln!("跳过：本机没有 node");
        return;
    }
    let root = temp_project("no-ready");
    write_bot(
        &root,
        "setInterval(() => {}, 1000); console.error('还没连上');",
    );
    let loaded = super::manifest::load(&root, "mc", Some("node")).unwrap();
    let adapter = super::CustomBotAdapter::new(BotId::from_uuid(Uuid::from_u128(4)), loaded);
    let error = match adapter.subscribe().await {
        Ok(_) => panic!("没发 ready 的子进程不能启动成功"),
        Err(error) => error,
    };
    assert_eq!(error.code(), -32002);
    assert!(error.to_string().contains("ready"));
    assert!(
        error.to_string().contains("还没连上"),
        "握手失败要带回子进程 stderr：{error}"
    );
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn outbound_line_matches_the_documented_shape() {
    let envelope = hbot_bot::OutboundEnvelope {
        id: OutboundId::from_uuid(Uuid::from_u128(9)),
        bot_id: BotId::from_uuid(Uuid::from_u128(8)),
        conversation_id: ConversationId::from_uuid(Uuid::from_u128(7)),
        conversation: ConversationRef::new("guild-1", ConversationKind::Group),
        text: "hello".to_owned(),
        reply_to: Some("m-1".to_owned()),
        attachment: None,
        keyboard: None,
        attempts: 2,
    };
    let line = protocol::outbound_line(&envelope);
    let value: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(value["type"], "outbound");
    assert_eq!(value["conversationId"], "guild-1");
    assert_eq!(value["kind"], "group");
    assert_eq!(value["replyTo"], "m-1");
    assert_eq!(value["attempts"], 2);
}
