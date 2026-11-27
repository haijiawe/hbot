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
use hbot_core::{ApprovalDecision, SessionId};
use hbot_rpc::Dispatcher;
use hbot_rpc::app::AppState;
use hbot_rpc::app::ids::UuidIds;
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

fn write_project(project: &Path, base_url: &str) {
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
             \"model\":\"mock-model\",\"maxSteps\":4,\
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

fn ok_data(response: Response, command: &str) -> serde_json::Value {
    match response {
        Response::Ok { data } => data.expect("命令应当返回 data"),
        other => panic!("{command} 失败：{other:?}"),
    }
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
    write_project(&project, &model.base_url());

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
        if !state.agent().is_busy(session_id) {
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }
    assert!(
        !state.agent().is_busy(session_id),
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
    write_project(&project, &model.base_url());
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
        if !state.agent().is_busy(session_id) {
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }
    assert!(
        !state.agent().is_busy(session_id),
        "回合结束后会话不能还在 busy"
    );
}
