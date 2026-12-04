//! 正向 WebSocket 客户端集成测试：用**进程内** mock OneBot 服务器（回环地址 +
//! 随机端口）验证收事件、发动作、心跳超时重连。
//!
//! 不连真实 NapCat：CI 里没有账号也不稳定；这里只验证协议层行为。

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message as WsMessage;

use hbot_adapters::AdapterError;
use hbot_adapters::platforms::onebot::backoff::Backoff;
use hbot_adapters::platforms::onebot::client::{OneBotClient, OneBotConfig, validate_ws_url};

/// 一条群消息事件（字段形状与真实 OneBot 11 一致）。
fn group_event_with_id(text: &str, message_id: i64) -> String {
    json!({
        "post_type": "message",
        "message_type": "group",
        "sub_type": "normal",
        "time": 1731652800,
        "self_id": 10000,
        "message_id": message_id,
        "user_id": 20001,
        "group_id": 30001,
        "raw_message": text,
        "font": 0,
        "sender": { "user_id": 20001, "nickname": "阿远" },
        "message": [{ "type": "text", "data": { "text": text } }]
    })
    .to_string()
}

fn group_event(text: &str) -> String {
    group_event_with_id(text, 4321)
}

/// 启动 mock 服务器，返回 ws 地址。
///
/// 行为：接受连接 → 推送一条群消息 → 对收到的每个动作帧回 `echo` + `data.message_id`。
// `result_large_err` 是 tungstenite 握手回调的签名决定的（`Err` 是 `ErrorResponse`），
// 这里只做测试断言，不可能变小。
#[allow(clippy::result_large_err)]
async fn spawn_mock_server(
    text: &'static str,
    authorization: Arc<Mutex<Option<String>>>,
) -> String {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind loopback");
    let address = listener.local_addr().expect("local addr");
    let url = format!("ws://{address}");

    tokio::spawn(async move {
        let (stream, _peer) = listener.accept().await.expect("accept");
        let mut ws = tokio_tungstenite::accept_hdr_async(
            stream,
            move |request: &tokio_tungstenite::tungstenite::handshake::server::Request,
                  response: tokio_tungstenite::tungstenite::handshake::server::Response| {
                let value = request
                    .headers()
                    .get("authorization")
                    .and_then(|raw| raw.to_str().ok())
                    .map(str::to_owned);
                *authorization.lock().expect("lock") = value;
                Ok(response)
            },
        )
        .await
        .expect("ws handshake");

        ws.send(WsMessage::text(group_event(text)))
            .await
            .expect("send event");

        while let Some(frame) = ws.next().await {
            let Ok(frame) = frame else { break };
            let Some(text) = frame.to_text().ok() else {
                continue;
            };
            let Ok(value) = serde_json::from_str::<Value>(text) else {
                continue;
            };
            let Some(echo) = value.get("echo").and_then(Value::as_str) else {
                continue;
            };
            let action = value
                .get("action")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let data = if action == "send_group_msg" {
                json!({ "message_id": 424242 })
            } else {
                json!({ "message_id": 515151 })
            };
            let response = json!({
                "status": "ok",
                "retcode": 0,
                "data": data,
                "echo": echo,
            });
            ws.send(WsMessage::text(response.to_string()))
                .await
                .expect("send response");
        }
    });

    url
}

fn fast_config(url: String) -> OneBotConfig {
    OneBotConfig::new(url)
        .with_heartbeat_timeout(None)
        .with_backoff(Backoff::new(
            Duration::from_millis(5),
            Duration::from_millis(20),
        ))
        .with_capacities(16, 8)
}

#[tokio::test]
async fn receives_event_and_sends_actions_over_websocket() {
    let seen_auth = Arc::new(Mutex::new(None));
    let url = spawn_mock_server("来自 mock 的消息", seen_auth.clone()).await;

    let mut client =
        OneBotClient::start(fast_config(url).with_token("test-token")).expect("client starts");

    let event = tokio::time::timeout(Duration::from_secs(5), client.next_event())
        .await
        .expect("event arrives in time")
        .expect("channel open");
    assert_eq!(event.text, "来自 mock 的消息");
    assert_eq!(event.sender_id, "20001");
    assert_eq!(event.conversation_external_id, "30001");
    assert_eq!(event.external_id, "4321");

    assert_eq!(
        seen_auth.lock().expect("lock").as_deref(),
        Some("Bearer test-token"),
        "access token 必须以 Authorization: Bearer 发送"
    );

    let data = client
        .send_group_msg(30001, "回复你", Some("4321"))
        .await
        .expect("send_group_msg succeeds");
    assert_eq!(data.get("message_id").and_then(Value::as_i64), Some(424242));

    let data = client
        .send_private_msg(20001, "私聊回复", None)
        .await
        .expect("send_private_msg succeeds");
    assert_eq!(data.get("message_id").and_then(Value::as_i64), Some(515151));

    client.shutdown().await;
}

#[tokio::test]
async fn heartbeat_timeout_triggers_reconnect() {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind loopback");
    let address = listener.local_addr().expect("local addr");
    let url = format!("ws://{address}");

    tokio::spawn(async move {
        // 第一条连接：握手成功后什么都不发，模拟"连接活着但心跳停了"。
        let (stream, _peer) = listener.accept().await.expect("first accept");
        let mut ws = tokio_tungstenite::accept_async(stream)
            .await
            .expect("first handshake");
        // 等到客户端心跳超时断开。
        while let Some(frame) = ws.next().await {
            if frame.is_err() {
                break;
            }
        }
        drop(ws);

        // 第二条连接：推送事件，证明客户端确实重连了。
        let (stream, _peer) = listener.accept().await.expect("second accept");
        let mut ws = tokio_tungstenite::accept_async(stream)
            .await
            .expect("second handshake");
        ws.send(WsMessage::text(group_event("重连之后的消息")))
            .await
            .expect("send after reconnect");
        // 保持连接，直到客户端停机。
        while let Some(frame) = ws.next().await {
            if frame.is_err() {
                break;
            }
        }
    });

    let config = OneBotConfig::new(url)
        .with_heartbeat_timeout(Some(Duration::from_millis(120)))
        .with_backoff(Backoff::new(
            Duration::from_millis(5),
            Duration::from_millis(20),
        ))
        .with_capacities(16, 8);
    let mut client = OneBotClient::start(config).expect("client starts");

    let event = tokio::time::timeout(Duration::from_secs(10), client.next_event())
        .await
        .expect("reconnected event arrives in time")
        .expect("channel open");
    assert_eq!(event.text, "重连之后的消息");

    client.shutdown().await;
}

#[tokio::test]
#[ignore = "30s wall-clock acceptance: cargo test -p hbot-adapters --test onebot_client offline_30s -- --ignored --nocapture"]
async fn offline_30s_events_are_delivered_in_order_after_reconnect() {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind loopback");
    let address = listener.local_addr().expect("local addr");
    let url = format!("ws://{address}");

    tokio::spawn(async move {
        // 第一条连接：正常握手，先送一条“断网前”的事件，然后像网线被拔掉一样直接断开。
        let (stream, _peer) = listener.accept().await.expect("first accept");
        let mut ws = tokio_tungstenite::accept_async(stream)
            .await
            .expect("first handshake");
        ws.send(WsMessage::text(group_event_with_id("断网前", 1)))
            .await
            .expect("send before outage");
        drop(ws);

        // 第二条连接：TCP 能连上，但 30s 内不做 WebSocket 握手 —— 模拟“网络黑洞”。
        // 客户端这 30s 里既收不到事件，也不该把已收到的事件丢掉或重放。
        let (stream, _peer) = listener.accept().await.expect("second accept");
        tokio::time::sleep(Duration::from_secs(30)).await;
        let mut ws = tokio_tungstenite::accept_async(stream)
            .await
            .expect("second handshake");
        ws.send(WsMessage::text(group_event_with_id("恢复后第一条", 2)))
            .await
            .expect("send after outage 1");
        ws.send(WsMessage::text(group_event_with_id("恢复后第二条", 3)))
            .await
            .expect("send after outage 2");

        // 保持连接，等客户端收完再停。
        while let Some(frame) = ws.next().await {
            if frame.is_err() {
                break;
            }
        }
    });

    // connect_timeout 必须大于 30s，否则客户端会在“网络黑洞”里自己超时重连，
    // 测到的就不是同一条 TCP 连接上的恢复。
    let config = OneBotConfig::new(url)
        .with_heartbeat_timeout(None)
        .with_connect_timeout(Some(Duration::from_secs(60)))
        .with_backoff(Backoff::new(
            Duration::from_millis(5),
            Duration::from_millis(20),
        ))
        .with_capacities(16, 8);
    let mut client = OneBotClient::start(config).expect("client starts");

    let before = tokio::time::timeout(Duration::from_secs(10), client.next_event())
        .await
        .expect("event before outage arrives")
        .expect("channel open");
    assert_eq!(before.external_id, "1");
    assert_eq!(before.text, "断网前");

    let started = Instant::now();
    let after_first = tokio::time::timeout(Duration::from_secs(60), client.next_event())
        .await
        .expect("event after outage arrives")
        .expect("channel open");
    let elapsed = started.elapsed();
    assert!(
        elapsed >= Duration::from_secs(30),
        "断网窗口必须真的等够 30s，实际 {elapsed:?}"
    );
    assert_eq!(after_first.external_id, "2");
    assert_eq!(after_first.text, "恢复后第一条");

    let after_second = tokio::time::timeout(Duration::from_secs(10), client.next_event())
        .await
        .expect("second event after outage arrives")
        .expect("channel open");
    assert_eq!(after_second.external_id, "3");
    assert_eq!(after_second.text, "恢复后第二条");

    client.shutdown().await;
}

#[tokio::test]
async fn action_fails_when_server_reports_error() {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind loopback");
    let address = listener.local_addr().expect("local addr");
    let url = format!("ws://{address}");

    tokio::spawn(async move {
        let (stream, _peer) = listener.accept().await.expect("accept");
        let mut ws = tokio_tungstenite::accept_async(stream)
            .await
            .expect("handshake");
        while let Some(frame) = ws.next().await {
            let Ok(frame) = frame else { break };
            let Some(text) = frame.to_text().ok() else {
                continue;
            };
            let Ok(value) = serde_json::from_str::<Value>(text) else {
                continue;
            };
            let Some(echo) = value.get("echo").and_then(Value::as_str) else {
                continue;
            };
            let response = json!({
                "status": "failed",
                "retcode": 1404,
                "msg": "群不存在",
                "echo": echo,
            });
            ws.send(WsMessage::text(response.to_string()))
                .await
                .expect("send error response");
        }
    });

    let client = OneBotClient::start(fast_config(url)).expect("client starts");
    let error = client
        .send_group_msg(99999, "hi", None)
        .await
        .expect_err("failed response must surface as error");
    assert!(
        error.to_string().contains("retcode=1404"),
        "错误信息要带平台 retcode: {error}"
    );
    assert!(matches!(error, AdapterError::Protocol { .. }), "{error:?}");
    client.shutdown().await;
}

#[tokio::test]
async fn invalid_urls_are_rejected_before_starting() {
    // `wss://` 自本次改动起是合法 URL（TLS 由 connect 阶段负责，
    // 真正的握手/证书校验见 `tests/tls_sockets.rs`）。
    assert!(validate_ws_url("wss://example.com/ws").is_ok());
    assert!(validate_ws_url("ws://127.0.0.1:6700/").is_ok());
    assert!(validate_ws_url("WSS://example.com/ws").is_ok());
    // 但 URL 校验仍然拒绝别的东西：不是"什么 scheme 都收"。
    assert!(validate_ws_url("").is_err());
    assert!(validate_ws_url("wss://").is_err());
    assert!(validate_ws_url("http://127.0.0.1:1").is_err());
    assert!(
        OneBotClient::start(OneBotConfig::new("ws://127.0.0.1:1").with_capacities(0, 1)).is_err()
    );
    assert!(OneBotClient::start(OneBotConfig::new("http://127.0.0.1:1")).is_err());
}

/// 群管动作与成员列表的线上字段必须与 OneBot 11 一致：`action` 名与 `params` 的键名都是
/// 协议契约，改错一个 NapCat 就会静默不执行。这里用真实 WebSocket 走一遍动作队列。
#[tokio::test]
async fn group_actions_use_documented_onebot_wire_shapes() {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind loopback");
    let address = listener.local_addr().expect("local addr");
    let url = format!("ws://{address}");
    let (seen_tx, mut seen_rx) = tokio::sync::mpsc::channel(16);

    tokio::spawn(async move {
        let (stream, _peer) = listener.accept().await.expect("accept");
        let mut ws = tokio_tungstenite::accept_async(stream)
            .await
            .expect("handshake");
        while let Some(frame) = ws.next().await {
            let Ok(frame) = frame else { break };
            let Some(text) = frame.to_text().ok() else {
                continue;
            };
            let Ok(value) = serde_json::from_str::<Value>(text) else {
                continue;
            };
            let Some(echo) = value.get("echo").and_then(Value::as_str) else {
                continue;
            };
            seen_tx.send(value.clone()).await.expect("record action");
            let data =
                if value.get("action").and_then(Value::as_str) == Some("get_group_member_list") {
                    json!([{ "user_id": 20001, "nickname": "成员", "role": "member" }])
                } else {
                    json!({})
                };
            let response = json!({ "status": "ok", "retcode": 0, "data": data, "echo": echo });
            ws.send(WsMessage::text(response.to_string()))
                .await
                .expect("reply ok");
        }
    });

    let client = OneBotClient::start(fast_config(url)).expect("client starts");
    let actions = client.action_handle();
    actions.set_group_ban(30001, 20001, 600).await.expect("ban");
    actions.set_group_ban(30001, 20001, 0).await.expect("unban");
    actions
        .set_group_kick(30001, 20001, false)
        .await
        .expect("kick");
    actions.delete_msg(4321).await.expect("recall");
    actions
        .set_group_card(30001, 20001, "新名片")
        .await
        .expect("card");
    actions
        .set_group_admin(30001, 20001, true)
        .await
        .expect("admin");
    actions
        .set_group_whole_ban(30001, true)
        .await
        .expect("whole ban");
    actions
        .set_group_special_title(30001, 20001, "头衔")
        .await
        .expect("title");
    actions
        .set_group_add_request("flag-1", "add", true, None)
        .await
        .expect("approve join");
    actions
        .set_group_add_request("flag-2", "invite", false, Some("广告账号"))
        .await
        .expect("reject join");
    let members = actions
        .send("get_group_member_list", json!({ "group_id": 30001 }))
        .await
        .expect("member list");
    assert_eq!(members.as_array().map(Vec::len), Some(1));

    let mut seen = Vec::new();
    while seen.len() < 11 {
        let value = seen_rx.recv().await.expect("server saw action");
        seen.push(value);
    }

    let expected = [
        (
            "set_group_ban",
            json!({ "group_id": 30001, "user_id": 20001, "duration": 600 }),
        ),
        (
            "set_group_ban",
            json!({ "group_id": 30001, "user_id": 20001, "duration": 0 }),
        ),
        (
            "set_group_kick",
            json!({ "group_id": 30001, "user_id": 20001, "reject_add_request": false }),
        ),
        ("delete_msg", json!({ "message_id": 4321 })),
        (
            "set_group_card",
            json!({ "group_id": 30001, "user_id": 20001, "card": "新名片" }),
        ),
        (
            "set_group_admin",
            json!({ "group_id": 30001, "user_id": 20001, "enable": true }),
        ),
        (
            "set_group_whole_ban",
            json!({ "group_id": 30001, "enable": true }),
        ),
        (
            "set_group_special_title",
            json!({ "group_id": 30001, "user_id": 20001, "special_title": "头衔" }),
        ),
        (
            "set_group_add_request",
            json!({ "flag": "flag-1", "sub_type": "add", "approve": true }),
        ),
        (
            "set_group_add_request",
            json!({ "flag": "flag-2", "sub_type": "invite", "approve": false, "reason": "广告账号" }),
        ),
        ("get_group_member_list", json!({ "group_id": 30001 })),
    ];
    for (actual, (action, params)) in seen.iter().zip(expected) {
        assert_eq!(actual.get("action").and_then(Value::as_str), Some(action));
        assert_eq!(actual.get("params"), Some(&params), "action {action}");
    }

    client.shutdown().await;
}

#[tokio::test]
async fn active_ping_pong_records_the_heartbeat_round_trip() {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind loopback");
    let address = listener.local_addr().expect("local addr");
    let url = format!("ws://{address}");

    tokio::spawn(async move {
        let (stream, _peer) = listener.accept().await.expect("accept");
        let mut ws = tokio_tungstenite::accept_async(stream)
            .await
            .expect("handshake");
        while let Some(frame) = ws.next().await {
            match frame {
                Ok(WsMessage::Ping(payload)) => {
                    ws.send(WsMessage::Pong(payload)).await.expect("reply pong");
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
    });

    let config = OneBotConfig::new(url)
        .with_heartbeat_timeout(None)
        .with_rtt_ping_interval(Duration::from_millis(100));
    let client = OneBotClient::start(config).expect("client starts");
    let metrics = client.heartbeat_metrics();

    tokio::time::timeout(Duration::from_secs(3), async {
        while metrics.last_rtt_ms().is_none() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("a ping/pong round trip must be observed in time");
    assert!(metrics.last_rtt_ms().is_some());

    client.shutdown().await;
}
