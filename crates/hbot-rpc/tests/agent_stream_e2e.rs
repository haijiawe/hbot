//! Agent 流式写盘端到端：真 `Dispatcher` + 真 `AppState` + 真 HTTP/SSE 客户端，
//! 模型是 `127.0.0.1` 上的脚本化回环服务端。
//!
//! 这条补的是 `real_llm_eval` 没覆盖、而用户“真机发一条消息”必然经过的那一段：
//!
//! `agent_send` → provider 逐块读 SSE → `agent.delta` → `write_file` 审批 →
//! `agent.diff` → `edit_apply` 落盘。
//!
//! 它**不碰外网、不需要 API key**：回环服务端按请求序号回放脚本，密钥只用于
//! 断言请求头。脚本故意把第一个回答拆成两个 text chunk、第二个回答再拆开，
//! 所以“流式”不是把完整文本一次性塞进一个事件。
//!
//! 这仍然不是“真模型”验收：真实 provider/模型的行为要在有 `agent.json` 或
//! `HBOT_LLM_*` 的环境里跑 `real_llm_eval`；本测试只钉住宿主侧链路，失败时
//! 能立刻区分“链路坏了”和“模型/凭据不对”。

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use hbot_adapters::SystemClock;
use hbot_core::{ApprovalDecision, BotId, ConversationId, SessionId};
use hbot_rpc::AppState;
use hbot_rpc::Dispatcher;
use hbot_rpc::UuidIds;
use hbot_rpc::dto::{AgentTurnState, Command, Event, Response};
use serde_json::json;
use tokio::time::{Instant, sleep, timeout_at};

static SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "hbot-agent-stream-{label}-{}-{seq}",
            std::process::id()
        ));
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

/// 一次请求的脚本：按 chunk 写出，每个 chunk 之间留一点时间，逼客户端真的逐块读。
type Script = Vec<Vec<u8>>;

struct ScriptedModel {
    addr: SocketAddr,
    requests: Arc<AtomicUsize>,
}

impl ScriptedModel {
    fn start(scripts: Vec<Script>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().expect("local addr");
        let requests = Arc::new(AtomicUsize::new(0));
        let queue = Arc::new(Mutex::new(VecDeque::from(scripts)));
        let count = Arc::clone(&requests);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else {
                    break;
                };
                count.fetch_add(1, Ordering::SeqCst);
                read_request(&mut stream);
                let script = queue.lock().expect("脚本队列未中毒").pop_front();
                match script {
                    Some(chunks) => write_stream(&mut stream, &chunks),
                    None => {
                        let _ = stream.write_all(
                            b"HTTP/1.1 500 Internal Server Error\r\ncontent-length: 0\r\n\r\n",
                        );
                    }
                }
            }
        });
        Self { addr, requests }
    }

    fn base_url(&self) -> String {
        format!("http://{}/v1", self.addr)
    }

    fn requests(&self) -> usize {
        self.requests.load(Ordering::SeqCst)
    }
}

/// 把请求头和 `Content-Length` 量的正文读干净，避免客户端刚写完就被关连接。
fn read_request(stream: &mut std::net::TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                buffer.extend_from_slice(&chunk[..n]);
                if buffer.len() > 512 * 1024 {
                    break;
                }
                if let Some(head_end) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&buffer[..head_end]).to_lowercase();
                    let length = head
                        .lines()
                        .find_map(|line| {
                            line.strip_prefix("content-length:")
                                .map(|value| value.trim().to_owned())
                        })
                        .and_then(|value| value.parse::<usize>().ok())
                        .unwrap_or(0);
                    if buffer.len() >= head_end + 4 + length {
                        break;
                    }
                }
            }
            Err(_) => break,
        }
    }
}

/// 用 `Transfer-Encoding: chunked` 回 SSE：每块单独 flush，块之间 `sleep`。
fn write_stream(stream: &mut std::net::TcpStream, chunks: &[Vec<u8>]) {
    let head = "HTTP/1.1 200 OK\r\n\
                content-type: text/event-stream\r\n\
                cache-control: no-cache\r\n\
                connection: close\r\n\
                transfer-encoding: chunked\r\n\
                \r\n";
    if stream.write_all(head.as_bytes()).is_err() {
        return;
    }
    for chunk in chunks {
        if stream
            .write_all(format!("{:x}\r\n", chunk.len()).as_bytes())
            .is_err()
        {
            return;
        }
        if stream.write_all(chunk).is_err() || stream.write_all(b"\r\n").is_err() {
            return;
        }
        if stream.flush().is_err() {
            return;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    let _ = stream.write_all(b"0\r\n\r\n");
    let _ = stream.flush();
}

fn sse(value: &serde_json::Value) -> Vec<u8> {
    format!("data: {value}\n\n").into_bytes()
}

fn done() -> Vec<u8> {
    b"data: [DONE]\n\n".to_vec()
}

fn first_model_turn() -> Script {
    let text_1 = json!({
        "id": "c1",
        "choices": [{"index": 0, "delta": {"role": "assistant", "content": "我来"}}]
    });
    let text_2 = json!({
        "id": "c1",
        "choices": [{"index": 0, "delta": {"content": "写一个文件。"}}]
    });
    let content = "来自 mock 模型\n";
    let args = json!({"path": "hello.txt", "content": content}).to_string();
    let tool = json!({
        "id": "c1",
        "choices": [{
            "index": 0,
            "delta": {
                "tool_calls": [{
                    "index": 0,
                    "id": "call_1",
                    "type": "function",
                    "function": {"name": "write_file", "arguments": args}
                }]
            }
        }]
    });
    let finish = json!({
        "id": "c1",
        "choices": [{"index": 0, "delta": {}, "finish_reason": "tool_calls"}],
        "usage": {"prompt_tokens": 11, "completion_tokens": 7, "total_tokens": 18}
    });
    vec![sse(&text_1), sse(&text_2), sse(&tool), sse(&finish), done()]
}

fn second_model_turn() -> Script {
    let text_1 = json!({
        "id": "c2",
        "choices": [{"index": 0, "delta": {"role": "assistant", "content": "文件"}}]
    });
    let text_2 = json!({
        "id": "c2",
        "choices": [{"index": 0, "delta": {"content": "已写好。"}}]
    });
    let finish = json!({
        "id": "c2",
        "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}],
        "usage": {"prompt_tokens": 20, "completion_tokens": 4, "total_tokens": 24}
    });
    vec![sse(&text_1), sse(&text_2), sse(&finish), done()]
}

/// 多文件回合：一次模型响应里给两个 `write_file` 工具调用，分别写 hello 与 world。
fn multi_file_model_turn() -> Script {
    let text = json!({
        "id": "m1",
        "choices": [{"index": 0, "delta": {"role": "assistant", "content": "我来写 hello 和 world 两个文件。"}}]
    });
    let hello = "export const hello = \"hello\";\n";
    let world = "export { hello as world } from \"./hello\";\n";
    let args_hello = json!({"path": "src/hello.ts", "content": hello}).to_string();
    let args_world = json!({"path": "src/world.ts", "content": world}).to_string();
    let tools = json!({
        "id": "m1",
        "choices": [{
            "index": 0,
            "delta": {
                "tool_calls": [
                    {
                        "index": 0,
                        "id": "call_hello",
                        "type": "function",
                        "function": {"name": "write_file", "arguments": args_hello}
                    },
                    {
                        "index": 1,
                        "id": "call_world",
                        "type": "function",
                        "function": {"name": "write_file", "arguments": args_world}
                    }
                ]
            }
        }]
    });
    let finish = json!({
        "id": "m1",
        "choices": [{"index": 0, "delta": {}, "finish_reason": "tool_calls"}],
        "usage": {"prompt_tokens": 15, "completion_tokens": 9, "total_tokens": 24}
    });
    vec![sse(&text), sse(&tools), sse(&finish), done()]
}

fn multi_file_final_turn() -> Script {
    let text_1 = json!({
        "id": "m2",
        "choices": [{"index": 0, "delta": {"role": "assistant", "content": "两个文件"}}]
    });
    let text_2 = json!({
        "id": "m2",
        "choices": [{"index": 0, "delta": {"content": "已写好。"}}]
    });
    let finish = json!({
        "id": "m2",
        "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}],
        "usage": {"prompt_tokens": 25, "completion_tokens": 4, "total_tokens": 29}
    });
    vec![sse(&text_1), sse(&text_2), sse(&finish), done()]
}

fn write_project(project: &Path, base_url: &str, max_steps: u32) {
    std::fs::create_dir_all(project.join("src")).expect("创建 src");
    std::fs::create_dir_all(project.join(".hbot")).expect("创建 .hbot");
    std::fs::write(
        project.join("hbot.json"),
        "{\"name\":\"agent-stream-e2e\",\"platform\":{\"kind\":\"local\"}}\n",
    )
    .expect("写 hbot.json");
    std::fs::write(
        project.join("bots.json"),
        "{\"bots\":[{\"id\":\"77777777-7777-4777-8777-777777777777\",\
         \"platform\":\"local\",\"name\":\"流式验收\"}]}\n",
    )
    .expect("写 bots.json");
    std::fs::write(
        project.join("src").join("main.ts"),
        "import { defineBot } from 'hbot';\n\
         export default defineBot({ async onMessage() {} });\n",
    )
    .expect("写 handler");
    std::fs::write(
        project.join(".hbot").join("agent.json"),
        format!(
            "{{\"baseUrl\":\"{base_url}\",\"apiKey\":\"sk-test-1234567890\",\
             \"model\":\"mock-model\",\"maxSteps\":{max_steps},\
             \"pluginNode\":\"node\",\
             \"provider\":\"openai\",\"sandbox\":\"workspace_write\"}}\n"
        ),
    )
    .expect("写 agent.json");
}

fn ok_void(response: Response, command: &str) {
    match response {
        Response::Ok { .. } => {}
        other => panic!("{command} 失败：{other:?}"),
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

/// 一次只发一个工具调用的模型响应；`call_id` 只用于 SSE 帧，不参与业务。
fn one_tool_turn(name: &str, arguments: serde_json::Value, call_id: &str) -> Script {
    let text = json!({
        "id": call_id,
        "choices": [{"index": 0, "delta": {"role": "assistant", "content": format!("调用 {name}。")}}]
    });
    let tool = json!({
        "id": call_id,
        "choices": [{
            "index": 0,
            "delta": {
                "tool_calls": [{
                    "index": 0,
                    "id": format!("call_{call_id}"),
                    "type": "function",
                    "function": {"name": name, "arguments": arguments.to_string()}
                }]
            }
        }]
    });
    let finish = json!({
        "id": call_id,
        "choices": [{"index": 0, "delta": {}, "finish_reason": "tool_calls"}],
        "usage": {"prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15}
    });
    vec![sse(&text), sse(&tool), sse(&finish), done()]
}

fn final_text_turn() -> Script {
    let text = json!({
        "id": "c4",
        "choices": [{"index": 0, "delta": {"role": "assistant", "content": "自定义 Bot 已跑通。"}}]
    });
    let finish = json!({
        "id": "c4",
        "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}],
        "usage": {"prompt_tokens": 30, "completion_tokens": 8, "total_tokens": 38}
    });
    vec![sse(&text), sse(&finish), done()]
}

fn project_final_text_turn() -> Script {
    let text = json!({
        "id": "p2",
        "choices": [{"index": 0, "delta": {"role": "assistant", "content": "完整项目已建好，打开后即可启动。"}}]
    });
    let finish = json!({
        "id": "p2",
        "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}],
        "usage": {"prompt_tokens": 30, "completion_tokens": 8, "total_tokens": 38}
    });
    vec![sse(&text), sse(&finish), done()]
}

/// 工具面端到端：真 Agent 回合里模型依次调 `custom_bot_create` / `custom_bot_start` /
/// `custom_bot_stop`，外部 Node 子进程真的 ready 并在 stop 时写盘退出。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_agent_turn_can_create_start_and_stop_a_custom_bot() {
    if !node_available() {
        eprintln!("跳过：本机没有 node");
        return;
    }
    let dir = TempDir::new("custom-bot-tools");
    let project = dir.path().join("project");
    let script = r#"
const fs = require('node:fs');
const readline = require('node:readline');
console.log(JSON.stringify({ type: 'ready', name: 'e2e' }));
const rl = readline.createInterface({ input: process.stdin });
rl.on('line', (line) => {
  const message = JSON.parse(line);
  if (message.type === 'stop') {
    fs.writeFileSync('stopped.txt', 'stopped\n');
    process.exit(0);
  }
});
fs.writeFileSync('started.txt', 'ready\n');
setInterval(() => {}, 1000);
"#;
    let model = ScriptedModel::start(vec![
        one_tool_turn(
            "custom_bot_create",
            json!({
                "id": "e2e",
                "name": "端到端 Bot",
                "script": script,
                "scriptName": "bot.cjs"
            }),
            "c1",
        ),
        one_tool_turn("custom_bot_start", json!({"id": "e2e"}), "c2"),
        one_tool_turn("custom_bot_stop", json!({"id": "e2e"}), "c3"),
        final_text_turn(),
    ]);
    write_project(&project, &model.base_url(), 6);

    let state = Arc::new(
        AppState::open(
            project.join(".hbot"),
            Arc::new(SystemClock),
            Arc::new(UuidIds),
        )
        .expect("打开 AppState"),
    );
    state.open_project(&project).await.expect("打开项目");
    state.wire_agent_custom_bots();
    let dispatcher = Dispatcher::new().with_state(Arc::clone(&state));
    let mut events = state.events().subscribe();

    let session_id = session_from(
        dispatcher
            .dispatch(Command::AgentSend {
                session_id: None,
                text: "请在项目里建一个自定义 Bot 并启停一次".to_string(),
            })
            .await,
    );

    let mut deltas = String::new();
    let mut approvals: Vec<String> = Vec::new();
    let mut saw_running = false;
    let mut saw_finished = false;
    let deadline = Instant::now() + Duration::from_secs(45);

    loop {
        let event = timeout_at(deadline, events.recv())
            .await
            .expect("45 秒内应收到下一条 Agent 事件")
            .expect("事件通道未关闭");
        match event {
            Event::AgentTurn {
                session_id: event_session,
                state,
                ..
            } => {
                assert_eq!(event_session, session_id);
                match state {
                    AgentTurnState::Running => saw_running = true,
                    AgentTurnState::Finished => saw_finished = true,
                    other => panic!("本轮不应以 {other:?} 收口"),
                }
            }
            Event::AgentDelta {
                session_id: event_session,
                text,
            } => {
                assert_eq!(event_session, session_id);
                deltas.push_str(&text);
            }
            Event::ApprovalRequest {
                approval_id, tool, ..
            } => {
                approvals.push(tool);
                let response = dispatcher
                    .dispatch(Command::AgentApprove {
                        approval_id,
                        decision: ApprovalDecision::Approve,
                        always: true,
                    })
                    .await;
                ok_void(response, "agent_approve");
            }
            _ => {}
        }

        if saw_finished && deltas.contains("自定义 Bot 已跑通。") {
            break;
        }
    }

    assert!(saw_running, "agent_send 必须先发 agent.turn running");
    assert!(saw_finished, "回合结束必须发 agent.turn finished");
    assert_eq!(model.requests(), 4, "应四次模型请求：建/启/停/收尾");
    assert!(
        approvals.iter().any(|tool| tool == "custom_bot_create"),
        "工具面必须真的经过审批：{approvals:?}"
    );
    assert!(
        project.join(".hbot/custom-bots/e2e/started.txt").is_file(),
        "外部 Node 子进程必须收到 ready 并落盘"
    );
    let stopped = project.join(".hbot/custom-bots/e2e/stopped.txt");
    let mut stopped_seen = false;
    for _ in 0..20 {
        if stopped.is_file() {
            stopped_seen = true;
            break;
        }
        sleep(Duration::from_millis(100)).await;
    }
    assert!(stopped_seen, "custom_bot_stop 必须让子进程走 stop 行退出");
    let bots = std::fs::read_to_string(project.join("bots.json")).expect("bots.json");
    assert!(
        bots.contains("\"customBot\": \"e2e\""),
        "bots.json 必须注册 custom 条目：{bots}"
    );

    for _ in 0..20 {
        if !state.agent_is_busy(session_id) {
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }
    assert!(
        !state.agent_is_busy(session_id),
        "回合结束后会话不能还在 busy"
    );
}

fn ok_data(response: Response, command: &str) -> serde_json::Value {
    match response {
        Response::Ok { data } => data.expect("命令应当返回 data"),
        other => panic!("{command} 失败：{other:?}"),
    }
}

/// 一句话造完整项目：Agent 调 `project_create` 生成脚手架 + 落库，但**不切换**
/// 当前 workspace；随后测试按用户路径 `ProjectOpen`，再 `bot_start` / `bot_inject`，
/// 证明生成物不是死文件，而是能真的跑起来回消息。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_agent_turn_can_create_a_complete_project_that_runs_after_opening() {
    let dir = TempDir::new("agent-project");
    let current = dir.path().join("current");
    let created = dir.path().join("created");
    let model = ScriptedModel::start(vec![
        one_tool_turn(
            "project_create",
            json!({
                "path": created.display().to_string(),
                "name": "售后知识库",
                "preset": "support-kb"
            }),
            "p1",
        ),
        project_final_text_turn(),
    ]);
    write_project(&current, &model.base_url(), 4);

    let state = Arc::new(
        AppState::open(
            current.join(".hbot"),
            Arc::new(SystemClock),
            Arc::new(UuidIds),
        )
        .expect("打开 AppState"),
    );
    state.open_project(&current).await.expect("打开当前项目");
    state.wire_agent_project();
    let dispatcher = Dispatcher::new().with_state(Arc::clone(&state));
    let mut events = state.events().subscribe();

    let session_id = session_from(
        dispatcher
            .dispatch(Command::AgentSend {
                session_id: None,
                text: "在隔壁目录建一个售后知识库 Bot 项目，类型 support-kb。".to_string(),
            })
            .await,
    );

    let mut deltas = String::new();
    let mut approvals: Vec<String> = Vec::new();
    let mut created_event: Option<(String, String)> = None;
    let mut saw_finished = false;
    let deadline = Instant::now() + Duration::from_secs(60);

    loop {
        let event = timeout_at(deadline, events.recv())
            .await
            .expect("60 秒内应收到下一条 Agent 事件")
            .expect("事件通道未关闭");
        match event {
            Event::AgentTurn { state, .. } => {
                if state == AgentTurnState::Finished {
                    saw_finished = true;
                }
            }
            Event::AgentDelta { text, .. } => deltas.push_str(&text),
            Event::ProjectCreated { path, name } => created_event = Some((path, name)),
            Event::ApprovalRequest {
                approval_id, tool, ..
            } => {
                approvals.push(tool);
                ok_void(
                    dispatcher
                        .dispatch(Command::AgentApprove {
                            approval_id,
                            decision: ApprovalDecision::Approve,
                            always: true,
                        })
                        .await,
                    "agent_approve",
                );
            }
            _ => {}
        }
        if saw_finished && deltas.contains("完整项目已建好") {
            break;
        }
    }

    assert!(saw_finished, "回合结束必须发 agent.turn finished");
    assert_eq!(model.requests(), 2, "应两次模型请求：建项目 / 收尾");
    assert!(
        approvals.iter().any(|tool| tool == "project_create"),
        "项目创建必须经过审批：{approvals:?}"
    );
    let (event_path, event_name) = created_event.expect("必须发 project.created 事件给 UI");
    assert_eq!(event_name, "售后知识库");
    assert!(
        !event_path.starts_with(r"\\?\"),
        "事件路径不应带 Windows canonicalize 前缀：{event_path}"
    );
    assert!(
        created.join("hbot.json").is_file()
            && created.join("src/main.ts").is_file()
            && created.join("src/features/support/feature.json").is_file()
            && created.join("bots.json").is_file(),
        "project_create 必须生成完整项目文件"
    );
    hbot_code::compile_project(&created).expect("Agent 生成的项目必须可编译");
    assert_eq!(
        state.project_root(),
        Some(std::fs::canonicalize(&current).expect("当前项目 realpath")),
        "Agent 工具不能静默切走当前项目"
    );

    for _ in 0..40 {
        if !state.agent_is_busy(session_id) {
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }

    // 模拟用户在「打开项目」里打开刚生成的路径；之后与 UI 新建项目走同一条运行链路。
    ok_void(
        dispatcher
            .dispatch(Command::ProjectOpen {
                path: created.display().to_string(),
            })
            .await,
        "project_open",
    );
    let bots: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(created.join("bots.json")).expect("读 bots.json"),
    )
    .expect("bots.json 是 JSON");
    let bot_id: BotId = bots["bots"][0]["id"]
        .as_str()
        .expect("project_create 应写入 local bot id")
        .parse()
        .expect("bot id 是 UUID");
    ok_void(
        dispatcher.dispatch(Command::BotStart { bot_id }).await,
        "bot_start",
    );
    let conversations = ok_data(
        dispatcher
            .dispatch(Command::BotConversations { bot_id })
            .await,
        "bot_conversations",
    );
    let conversation_id: ConversationId = conversations[0]["conversationId"]
        .as_str()
        .expect("bot_start 后应有 local:default 会话")
        .parse()
        .expect("conversationId 是 UUID");
    ok_void(
        dispatcher
            .dispatch(Command::BotInject {
                bot_id,
                conversation_id,
                text: "你好".to_string(),
            })
            .await,
        "bot_inject",
    );

    let reply_deadline = Instant::now() + Duration::from_secs(60);
    let mut reply: Option<String> = None;
    while reply.is_none() {
        let event = timeout_at(reply_deadline, events.recv())
            .await
            .expect("60 秒内应收到 Bot 的回复事件")
            .expect("事件通道未关闭");
        if let Event::RunLog { line, .. } = event
            && let Some(text) = line.strip_prefix("[reply] ")
        {
            reply = Some(text.to_owned());
        }
    }
    let reply = reply.expect("Agent 生成的项目应回消息");
    assert!(
        reply.contains("转人工"),
        "support-kb preset 的功能包应在运行时生效，实际回复：{reply:?}"
    );

    ok_void(
        dispatcher.dispatch(Command::BotStop { bot_id }).await,
        "bot_stop",
    );
}

fn session_from(response: Response) -> SessionId {
    let data = ok_data(response, "agent_send");
    data["sessionId"]
        .as_str()
        .expect("agent_send 新建会话应返回 sessionId")
        .parse::<SessionId>()
        .expect("sessionId 是 UUID")
}

/// 一条用户消息的完整链路：流式文本 → 审批 → Diff → 落盘。
///
/// 30 秒总超时；任何一步没来都直接失败，并打印已收到的事件摘要。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_agent_turn_streams_text_then_applies_a_write_diff() {
    let dir = TempDir::new("turn");
    let project = dir.path().join("project");
    let model = ScriptedModel::start(vec![first_model_turn(), second_model_turn()]);
    write_project(&project, &model.base_url(), 4);

    let state = Arc::new(
        AppState::open(
            project.join(".hbot"),
            Arc::new(SystemClock),
            Arc::new(UuidIds),
        )
        .expect("打开 AppState"),
    );
    state.open_project(&project).await.expect("打开项目");
    let dispatcher = Dispatcher::new().with_state(Arc::clone(&state));
    let mut events = state.events().subscribe();

    let session_id = session_from(
        dispatcher
            .dispatch(Command::AgentSend {
                session_id: None,
                text: "请写 hello.txt".to_string(),
            })
            .await,
    );

    let mut deltas = String::new();
    let mut delta_events = 0usize;
    let mut saw_approval = false;
    let mut applied = false;
    let mut saw_running = false;
    let mut saw_finished = false;
    let deadline = Instant::now() + Duration::from_secs(30);

    loop {
        let event = timeout_at(deadline, events.recv())
            .await
            .expect("30 秒内应收到下一条 Agent 事件")
            .expect("事件通道未关闭");
        match event {
            Event::AgentTurn {
                session_id: event_session,
                state,
                ..
            } => {
                assert_eq!(event_session, session_id);
                match state {
                    AgentTurnState::Running => saw_running = true,
                    AgentTurnState::Finished => saw_finished = true,
                    other => panic!("本轮不应以 {other:?} 收口"),
                }
            }
            Event::AgentDelta {
                session_id: event_session,
                text,
            } => {
                assert_eq!(event_session, session_id);
                delta_events += 1;
                deltas.push_str(&text);
            }
            Event::ApprovalRequest {
                approval_id, tool, ..
            } => {
                assert_eq!(tool, "write_file", "应只请求写文件审批");
                saw_approval = true;
                let response = dispatcher
                    .dispatch(Command::AgentApprove {
                        approval_id,
                        decision: ApprovalDecision::Approve,
                        always: true,
                    })
                    .await;
                ok_void(response, "agent_approve");
            }
            Event::AgentDiff { edit_id, files } => {
                let accepted: Vec<u32> = files
                    .iter()
                    .flat_map(|file| file.hunks.iter().map(|hunk| hunk.index))
                    .collect();
                assert!(!accepted.is_empty(), "Diff 至少要有一个块");
                let response = dispatcher
                    .dispatch(Command::EditApply {
                        edit_id,
                        accept_hunks: accepted,
                    })
                    .await;
                ok_void(response, "edit_apply");
                applied = true;
            }
            _ => {}
        }

        if applied && saw_finished && deltas.contains("文件已写好。") {
            break;
        }
    }

    assert!(saw_running, "agent_send 必须先发 agent.turn running");
    assert!(saw_finished, "回合结束必须发 agent.turn finished");
    assert!(saw_approval, "写文件必须先经过审批");
    assert!(applied, "必须收到 Diff 并成功应用");
    assert!(
        delta_events >= 2,
        "SSE 的多个 chunk 应变成多条 agent.delta，而不是一次性事件：{delta_events}"
    );
    assert!(
        deltas.contains("我来") && deltas.contains("写一个文件。"),
        "流式文本丢了：{deltas}"
    );
    assert_eq!(
        model.requests(),
        2,
        "应恰好两次模型请求（工具调用 + 回填后的最终回答）"
    );
    assert_eq!(
        std::fs::read_to_string(project.join("hello.txt")).expect("读落盘文件"),
        "来自 mock 模型\n",
        "Diff 接受后应写入提案内容"
    );

    // 事件可能比回合收尾早一拍；给状态机一点时间落到 idle，再断言。
    for _ in 0..20 {
        if !state.agent_is_busy(session_id) {
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }
    assert!(
        !state.agent_is_busy(session_id),
        "回合结束后会话不能还在 busy"
    );
}

/// 多文件验收：一条用户消息里模型一次给两个 `write_file`，两个文件各自出 Diff、
/// 各自落盘；这正是 `docs/17-mvp-acceptance-evidence.md` 第 1 项缺的那段。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_agent_turn_streams_text_then_applies_multi_file_diffs() {
    let dir = TempDir::new("multi");
    let project = dir.path().join("project");
    let model = ScriptedModel::start(vec![multi_file_model_turn(), multi_file_final_turn()]);
    write_project(&project, &model.base_url(), 4);
    // 把脚手架里的 main.ts 删掉，让 src 只剩 agent 要写的两个文件 —— 更接近
    // “新项目从空开始写 hello→world”，而不是“往已有文件旁边加两个文件”。
    std::fs::remove_file(project.join("src").join("main.ts")).expect("清空 src 脚手架");

    let state = Arc::new(
        AppState::open(
            project.join(".hbot"),
            Arc::new(SystemClock),
            Arc::new(UuidIds),
        )
        .expect("打开 AppState"),
    );
    state.open_project(&project).await.expect("打开项目");
    let dispatcher = Dispatcher::new().with_state(Arc::clone(&state));
    let mut events = state.events().subscribe();

    let session_id = session_from(
        dispatcher
            .dispatch(Command::AgentSend {
                session_id: None,
                text: "请写 hello 和 world 两个文件".to_string(),
            })
            .await,
    );

    let mut deltas = String::new();
    let mut delta_events = 0usize;
    let mut approvals = 0usize;
    let mut diff_paths: Vec<String> = Vec::new();
    let mut diff_events = 0usize;
    let mut applied = 0usize;
    let mut saw_running = false;
    let mut saw_finished = false;
    let deadline = Instant::now() + Duration::from_secs(30);

    loop {
        let event = timeout_at(deadline, events.recv())
            .await
            .expect("30 秒内应收到下一条 Agent 事件")
            .expect("事件通道未关闭");
        match event {
            Event::AgentTurn {
                session_id: event_session,
                state,
                ..
            } => {
                assert_eq!(event_session, session_id);
                match state {
                    AgentTurnState::Running => saw_running = true,
                    AgentTurnState::Finished => saw_finished = true,
                    other => panic!("本轮不应以 {other:?} 收口"),
                }
            }
            Event::AgentDelta {
                session_id: event_session,
                text,
            } => {
                assert_eq!(event_session, session_id);
                delta_events += 1;
                deltas.push_str(&text);
            }
            Event::ApprovalRequest {
                approval_id, tool, ..
            } => {
                assert_eq!(tool, "write_file", "应只请求写文件审批");
                approvals += 1;
                let response = dispatcher
                    .dispatch(Command::AgentApprove {
                        approval_id,
                        decision: ApprovalDecision::Approve,
                        always: true,
                    })
                    .await;
                ok_void(response, "agent_approve");
            }
            Event::AgentDiff { edit_id, files } => {
                diff_events += 1;
                for file in &files {
                    diff_paths.push(file.path.clone());
                }
                let accepted: Vec<u32> = files
                    .iter()
                    .flat_map(|file| file.hunks.iter().map(|hunk| hunk.index))
                    .collect();
                assert!(!accepted.is_empty(), "每个 Diff 至少要有一个块");
                let response = dispatcher
                    .dispatch(Command::EditApply {
                        edit_id,
                        accept_hunks: accepted,
                    })
                    .await;
                ok_void(response, "edit_apply");
                applied += 1;
            }
            _ => {}
        }

        if saw_finished && deltas.contains("两个文件已写好。") {
            break;
        }
    }

    assert!(saw_running, "agent_send 必须先发 agent.turn running");
    assert!(saw_finished, "回合结束必须发 agent.turn finished");
    assert!(approvals >= 1, "写文件必须先经过审批");
    assert!(diff_events >= 1, "必须至少收到一个 Diff");
    assert!(applied >= 1, "必须成功应用 Diff");
    assert!(
        delta_events >= 2,
        "SSE 的多个 chunk 应变成多条 agent.delta：{delta_events}"
    );
    assert!(
        deltas.contains("hello 和 world") && deltas.contains("两个文件已写好。"),
        "流式文本丢了：{deltas}"
    );
    assert_eq!(
        model.requests(),
        2,
        "多工具回合也应恰好两次模型请求（工具调用 + 回填后的最终回答）"
    );

    // 两个文件都必须出现在 Diff 里，且接受后内容各自落盘。
    assert!(
        diff_paths.iter().any(|path| path.ends_with("src/hello.ts")),
        "Diff 缺 hello.ts：{diff_paths:?}"
    );
    assert!(
        diff_paths.iter().any(|path| path.ends_with("src/world.ts")),
        "Diff 缺 world.ts：{diff_paths:?}"
    );
    assert_eq!(
        std::fs::read_to_string(project.join("src/hello.ts")).expect("读 hello.ts"),
        "export const hello = \"hello\";\n"
    );
    assert_eq!(
        std::fs::read_to_string(project.join("src/world.ts")).expect("读 world.ts"),
        "export { hello as world } from \"./hello\";\n"
    );

    for _ in 0..20 {
        if !state.agent_is_busy(session_id) {
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }
    assert!(
        !state.agent_is_busy(session_id),
        "回合结束后会话不能还在 busy"
    );
}
