//! `http.get` 的端到端验收：从 `hbot.json` 到真 socket。
//!
//! 这个文件钉的是"宿主 API 真的会发请求"这件事，两段链路都走真的：
//!
//! * **生产链路**（[`bot_start`](hbot_rpc::dto::Command::BotStart) → `PlatformRouter` →
//!   `LocalAdapter` → 真 `SandboxHandler` → QuickJS → `hbot-adapters` 的 HTTP 客户端）——
//!   证明 `sandbox_handler.rs` 的构造点真的把 transport 装进了沙箱；
//! * **决策链路**（真 `Sandbox::spawn_with_http` + 真 `Sandbox::dispatch` + 真 transport +
//!   真 loopback server）—— 证明清单允许/拒绝、只读档、超限截断这些判据在完整链路上生效。
//!
//! **不联网**：服务端是 `127.0.0.1` 上 `TcpListener::bind(...,0)` 起的进程内 loopback，
//! 端口由内核分配。
//!
//! ## 关于回环地址（策略 C 之后）
//!
//! 2026-11-16 之前，适配层还会按地址位置拒一次私网/回环，于是"清单允许 `127.0.0.1` 就能连上"
//! 在生产路径上并不成立，成功类用例只能靠 `with_allowed_hosts` 点名逃生。
//!
//! 决策改成 **C**（网络范围完全由清单决定，见 `docs/02-architecture.md` §6.6）之后，生产传输
//! `AdaptersHttpTransport::new()` 把 `allow_private` 置真，**清单授权即可连回环**。
//! 所以现在 A 组用例走的就是生产构造，不需要测试专用后门：
//! `the_production_transport_reaches_loopback_when_the_manifest_allows_it` 直接钉住这一点。
//!
//! 授权判据仍然只有一份（`hbot-code` 的 `permissions::authorize`）：空清单、端口不符、
//! 主机不符、只读档，全部在那里就拒，一个字节都到不了适配层。

use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use hbot_adapters::SystemClock;
use hbot_code::{Limits, Sandbox, compile_project, manifest};
use hbot_core::domain::SandboxMode;
use hbot_rpc::AppState;
use hbot_rpc::Dispatcher;
use hbot_rpc::UuidIds;
use hbot_rpc::dto::{Command, Response};
use hbot_rpc::test_support::runtime::net::{AdaptersHttpTransport, http_config_with};
use serde_json::json;

const BOT_UUID: &str = "22222222-2222-4222-8222-222222222222";
const LOCAL_EXTERNAL_ID: &str = "local:default";
const REPLY_PREFIX: &str = "[reply] ";

// ---------------------------------------------------------------------------
// 进程内 loopback server（真 socket，真 HTTP/1.1）
// ---------------------------------------------------------------------------

/// 一个只会说 "200 OK + 固定正文" 的回环服务端，并记住被连过几次。
struct Loopback {
    addr: SocketAddr,
    count: Arc<AtomicUsize>,
}

impl Loopback {
    fn start(body: Vec<u8>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().expect("local addr");
        let count = Arc::new(AtomicUsize::new(0));
        let hits = Arc::clone(&count);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else {
                    continue;
                };
                hits.fetch_add(1, Ordering::SeqCst);
                // 读到请求头结束就够（我们只需要一个合法的请求）
                let mut buffer = Vec::new();
                let mut chunk = [0u8; 512];
                loop {
                    match stream.read(&mut chunk) {
                        Ok(0) => break,
                        Ok(read) => {
                            buffer.extend_from_slice(&chunk[..read]);
                            if buffer.windows(4).any(|window| window == b"\r\n\r\n") {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                let mut response = Vec::new();
                response.extend_from_slice(b"HTTP/1.1 200 OK\r\n");
                response.extend_from_slice(b"Content-Type: text/plain\r\n");
                response.extend_from_slice(b"X-Server: loopback\r\n");
                response.extend_from_slice(
                    format!("Content-Length: {}\r\n\r\n", body.len()).as_bytes(),
                );
                response.extend_from_slice(&body);
                let _ = stream.write_all(&response);
                let _ = stream.flush();
                let _ = stream.shutdown(Shutdown::Both);
            }
        });
        Self { addr, count }
    }

    fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.addr)
    }

    fn port(&self) -> u16 {
        self.addr.port()
    }

    fn count(&self) -> usize {
        self.count.load(Ordering::SeqCst)
    }
}

/// A loopback server that echoes the whole request (head + body) back.
///
/// Used only by the POST case: it proves the method, `Content-Type` and body
/// crossed every layer instead of being dropped on the way.
struct EchoServer {
    addr: SocketAddr,
    count: Arc<AtomicUsize>,
}

impl EchoServer {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind echo loopback");
        let addr = listener.local_addr().expect("local addr");
        let count = Arc::new(AtomicUsize::new(0));
        let hits = Arc::clone(&count);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else {
                    continue;
                };
                hits.fetch_add(1, Ordering::SeqCst);
                let mut request = Vec::new();
                let mut chunk = [0u8; 1024];
                // Read the head.
                while !request.windows(4).any(|window| window == b"\r\n\r\n") {
                    match stream.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(read) => request.extend_from_slice(&chunk[..read]),
                    }
                }
                // Read exactly Content-Length more bytes.
                let head_end = request
                    .windows(4)
                    .position(|window| window == b"\r\n\r\n")
                    .map_or(request.len(), |position| position + 4);
                let head = String::from_utf8_lossy(&request[..head_end]).to_ascii_lowercase();
                let length = head
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length:"))
                    .and_then(|value| value.trim().parse::<usize>().ok())
                    .unwrap_or(0);
                while request.len() < head_end + length {
                    match stream.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(read) => request.extend_from_slice(&chunk[..read]),
                    }
                }
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n",
                    request.len()
                );
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.write_all(&request);
                let _ = stream.flush();
                let _ = stream.shutdown(Shutdown::Both);
            }
        });
        Self { addr, count }
    }

    fn url(&self) -> String {
        format!("http://{}/search", self.addr)
    }

    fn count(&self) -> usize {
        self.count.load(Ordering::SeqCst)
    }
}

// ---------------------------------------------------------------------------
// 临时项目目录
// ---------------------------------------------------------------------------

static SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("hbot-http-{label}-{}-{seq}", std::process::id()));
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

/// 生成的 handler：调 `http.get`，成功回 `OK <status> <body>`，失败回 `ERR <message>`。
///
/// 捕获 rejection 是刻意的：拒绝对模型代码是 **JS 异常**（所以 `try`/`catch` 能用），
/// 消息里带 `HBOT_HTTP_DENIED` / `HBOT_HTTP_FAILED` 前缀，正好用来断言。
fn handler_source(url: &str) -> String {
    let template = r#"import { defineBot, http } from 'hbot';

export default defineBot({
  async onMessage(ctx) {
    try {
      const res = await http.get('__URL__');
      ctx.reply('OK ' + res.status + ' ' + res.body);
    } catch (error) {
      ctx.reply('ERR ' + (error && error.message ? error.message : String(error)));
    }
  },
});
"#;
    template.replace("__URL__", url)
}

/// 同一份 handler，但走 `ctx.http.get` 且**不传 options**：验证事件上下文上的
/// HTTP 面与模块级 `http.get` 等价，`options` 可省略。
fn ctx_handler_source(url: &str) -> String {
    let template = r#"import { defineBot } from 'hbot';

export default defineBot({
  async onMessage(ctx) {
    try {
      const res = await ctx.http.get('__URL__');
      ctx.reply('OK ' + res.status + ' ' + res.body);
    } catch (error) {
      ctx.reply('ERR ' + (error && error.message ? error.message : String(error)));
    }
  },
});
"#;
    template.replace("__URL__", url)
}

/// Same handler, but `ctx.http.post(url, body, { contentType })`.
///
/// The body is a real form body (the shape `animetrace` uses), so a dropped
/// body or a missing `Content-Type` shows up in the echoed request text.
fn ctx_post_handler_source(url: &str) -> String {
    let template = r#"import { defineBot } from 'hbot';

export default defineBot({
  async onMessage(ctx) {
    try {
      const res = await ctx.http.post(
        '__URL__',
        'url=https%3A%2F%2Fexample.test%2Fa.png&is_multi=1',
        { contentType: 'application/x-www-form-urlencoded', maxBytes: 8192 },
      );
      ctx.reply('OK ' + res.status + ' ' + res.body);
    } catch (error) {
      ctx.reply('ERR ' + (error && error.message ? error.message : String(error)));
    }
  },
});
"#;
    template.replace("__URL__", url)
}

/// 写一个真项目：`src/main.ts` + `hbot.json`（`permissions.http` 由参数给）。
fn write_project(root: &Path, source: &str, http: &[String]) {
    std::fs::create_dir_all(root.join("src")).expect("创建 src");
    std::fs::write(root.join("src").join("main.ts"), source).expect("写 handler");
    let manifest = serde_json::json!({
        "name": "http-e2e",
        "platform": { "kind": "local" },
        "permissions": { "http": http },
    });
    std::fs::write(
        root.join(manifest::MANIFEST_FILE),
        serde_json::to_string_pretty(&manifest).expect("manifest json"),
    )
    .expect("写 hbot.json");
}

// ---------------------------------------------------------------------------
// A. 生产链路：bot_start → SandboxHandler → http.get
// ---------------------------------------------------------------------------

struct Harness {
    _dir: TempDir,
    state: Arc<AppState>,
    dispatcher: Dispatcher,
}

impl Harness {
    async fn new(label: &str, source: &str, allow: &[String]) -> Self {
        let dir = TempDir::new(label);
        let project = dir.path().join("project");
        write_project(&project, source, allow);
        std::fs::write(
            project.join("bots.json"),
            format!(r#"{{"bots":[{{"id":"{BOT_UUID}","platform":"local","name":"本地试跑"}}]}}"#),
        )
        .expect("写 bots.json");

        let state = AppState::open(
            dir.path().join("data"),
            Arc::new(SystemClock),
            Arc::new(UuidIds),
        )
        .expect("打开 AppState");
        state.open_project(&project).await.expect("打开项目");
        let state = Arc::new(state);
        let dispatcher = Dispatcher::new().with_state(Arc::clone(&state));
        Self {
            _dir: dir,
            state,
            dispatcher,
        }
    }

    fn bot(&self) -> hbot_core::BotId {
        hbot_core::BotId::from_uuid(uuid::Uuid::parse_str(BOT_UUID).expect("bot uuid"))
    }

    async fn dispatch(&self, command: Command) -> Response {
        self.dispatcher.dispatch(command).await
    }

    /// 启动 bot 并注入一条消息，最后返回 run log 里的回复文本。
    ///
    /// 走的是产品路径：`bot_start` 建 runtime，`bot_inject` 让消息真的进入
    /// `SandboxHandler`（第一次注入时才编译 + 起 isolate）。
    async fn say(&self, text: &str) -> Vec<String> {
        let bot = self.bot();
        assert_ok(&self.dispatch(Command::BotStart { bot_id: bot }).await);
        let conversation = self
            .state
            .store()
            .get_conversation_by_external(&bot, LOCAL_EXTERNAL_ID)
            .expect("读会话")
            .expect("bot_start 应建好 local:default 会话");
        assert_ok(
            &self
                .dispatch(Command::BotInject {
                    bot_id: bot,
                    conversation_id: conversation.id,
                    text: text.to_owned(),
                })
                .await,
        );
        wait_for("run log 里出现回复", || !self.replies(bot).is_empty()).await;
        let replies = self.replies(bot);
        assert_ok(&self.dispatch(Command::BotStop { bot_id: bot }).await);
        replies
    }

    fn replies(&self, bot: hbot_core::BotId) -> Vec<String> {
        self.state
            .store()
            .list_logs(Some(&bot), 256)
            .expect("读日志")
            .into_iter()
            .filter_map(|row| row.line.strip_prefix(REPLY_PREFIX).map(str::to_owned))
            .collect()
    }
}

fn assert_ok(response: &Response) {
    match response {
        Response::Ok { .. } => {}
        Response::Error { error } => panic!("期望成功，实际失败 {}：{}", error.code, error.message),
    }
}

async fn wait_for(label: &str, mut condition: impl FnMut() -> bool) {
    for _ in 0..240 {
        if condition() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("等待超时：{label}");
}

/// 清单里 `permissions.http: []` = 全禁：拒在授权判断，server 一个请求都收不到。
#[tokio::test]
async fn an_empty_allow_list_denies_and_never_reaches_the_server() {
    let server = Loopback::start(b"should never be fetched".to_vec());
    let harness = Harness::new("empty", &handler_source(&server.url("/x")), &[]).await;

    let replies = harness.say("hi").await;

    assert_eq!(replies.len(), 1, "应该只有一条回复：{replies:?}");
    assert!(
        replies[0].contains("HBOT_HTTP_DENIED"),
        "空清单必须是 DENIED：{replies:?}"
    );
    assert!(
        replies[0].contains("permissions.http is empty"),
        "拒绝理由要指向空清单：{replies:?}"
    );
    assert_eq!(server.count(), 0, "被拒的请求不该连到 server");
}

/// 清单写的是**别的端口**：主机对得上、端口对不上 → 拒，server 0 请求。
#[tokio::test]
async fn a_wrong_port_is_denied_and_never_reaches_the_server() {
    let server = Loopback::start(b"should never be fetched".to_vec());
    let harness = Harness::new(
        "wrongport",
        &handler_source(&server.url("/x")),
        &["127.0.0.1:1".to_owned()],
    )
    .await;

    let replies = harness.say("hi").await;

    assert!(
        replies[0].contains("HBOT_HTTP_DENIED"),
        "端口不匹配必须被拒：{replies:?}"
    );
    assert_eq!(server.count(), 0, "被拒的请求不该连到 server");
}

/// **生产传输确实装上了，且按清单授权真的能连上回环**（策略 C）。
///
/// 清单写 `*` → `hbot-code` 的 `permissions::authorize` 放行 → **生产**传输
/// `AdaptersHttpTransport::new()`（`allow_private: true`）→ 真连本机 loopback 拿到正文。
///
/// 这条同时钉住两件事：
/// 1. transport 真的装进了沙箱（没装上会是 `no HTTP transport is installed in this sandbox`）；
/// 2. 适配层**不再**按地址位置二次拒绝——2026-11-16 的策略 C 就是这样定义的
///    （见 `docs/02-architecture.md` §6.6）：写 `127.0.0.1:11434` 就该连得上。
#[tokio::test]
async fn the_production_transport_reaches_loopback_when_the_manifest_allows_it() {
    let server = Loopback::start(b"hello from production transport".to_vec());
    let harness = Harness::new(
        "installed",
        &handler_source(&server.url("/x")),
        &["*".to_owned()],
    )
    .await;

    let replies = harness.say("hi").await;

    assert_eq!(
        replies,
        vec!["OK 200 hello from production transport".to_owned()],
        "生产传输必须按清单授权真的连上回环：{replies:?}"
    );
    assert_eq!(server.count(), 1, "应当恰好发出一条真请求");
}

/// 消息上下文上的 `ctx.http.get(url)`（不传 options）与模块级 `http.get` 等价。
///
/// 功能包都按 `ctx.http` 写；事件对象没挂这个面时它们会在运行时
/// `Cannot read properties of undefined (reading 'get')`，而只测模块级
/// `http.get` 的用例仍然是绿的 —— 所以这里必须从 `ctx` 走一遍真请求。
#[tokio::test]
async fn the_message_context_http_surface_reaches_the_same_transport() {
    let server = Loopback::start(b"hello from ctx.http".to_vec());
    let harness = Harness::new(
        "ctx-http",
        &ctx_handler_source(&server.url("/x")),
        &["*".to_owned()],
    )
    .await;

    let replies = harness.say("hi").await;

    assert_eq!(
        replies,
        vec!["OK 200 hello from ctx.http".to_owned()],
        "ctx.http.get 必须能按清单授权真的连上回环，且 options 可省略：{replies:?}"
    );
    assert_eq!(server.count(), 1, "应当恰好发出一条真请求");
}

/// `ctx.http.post` 真的把方法、`Content-Type` 与正文送到服务端。
///
/// 这是 `animetrace` / 百度审核这类 POST-only 接口的地基：只测 `get` 时，
/// POST 被悄悄降级成空 GET 也不会红。
#[tokio::test]
async fn the_message_context_http_post_carries_method_content_type_and_body() {
    let server = EchoServer::start();
    let harness = Harness::new(
        "ctx-http-post",
        &ctx_post_handler_source(&server.url()),
        &["*".to_owned()],
    )
    .await;

    let replies = harness.say("hi").await;
    let reply = replies.join("\n");

    assert!(
        reply.starts_with("url=https%3A%2F%2Fexample.test%2Fa.png&is_multi=1")
            && reply.contains("OK 200 POST /search HTTP/1.1"),
        "POST 必须成功并回显请求：{reply:?}"
    );
    assert!(
        reply.contains("Content-Type: application/x-www-form-urlencoded"),
        "Content-Type 必须送到：{reply:?}"
    );
    assert!(
        reply.contains("url=https%3A%2F%2Fexample.test%2Fa.png&is_multi=1"),
        "表单正文必须送到：{reply:?}"
    );
    assert_eq!(server.count(), 1, "应当恰好发出一条真请求");
}

// ---------------------------------------------------------------------------
// B. 决策链路：真 Sandbox + 真 dispatch + 真 transport + 真 loopback
// ---------------------------------------------------------------------------

/// 编译一个项目、按 `hbot.json` 建配置、跑一次 `dispatch`，返回 handler 的回复。
///
/// 组装走 [`http_config_with`] —— 也就是生产路径 `http_config` 用的**同一段**接线，
/// 只是换了一个传输（成功类用例必须点名回环主机，见文件头）。
fn dispatch_with(
    label: &str,
    mode: SandboxMode,
    allow: &[&str],
    transport: AdaptersHttpTransport,
    max_bytes: Option<usize>,
    url: &str,
) -> Vec<String> {
    let dir = TempDir::new(label);
    let allow: Vec<String> = allow.iter().map(|entry| (*entry).to_owned()).collect();
    write_project(dir.path(), &handler_source(url), &allow);

    let manifest = manifest::load(dir.path()).expect("hbot.json 可解析");
    let mut config = http_config_with(&manifest, mode, transport);
    if let Some(max_bytes) = max_bytes {
        config = config.with_max_bytes(max_bytes);
    }

    let compiled = compile_project(dir.path()).expect("项目可编译");
    let sandbox =
        Sandbox::spawn_with_http(compiled, Limits::default(), config).expect("isolate 起");
    sandbox
        .dispatch(&json!({ "payload": { "text": "hi" } }))
        .expect("handler 跑得完")
        .replies
}

/// 清单允许 + 传输放行这一个回环主机 → 真的拿到 status 与 body。
///
/// `127.0.0.1` 的放行是**测试专用**的（见文件头）：生产传输不点名就拒回环。
#[test]
fn an_allowed_loopback_host_returns_status_and_body() {
    let server = Loopback::start(b"hello from loopback".to_vec());
    let allow = format!("127.0.0.1:{}", server.port());

    let replies = dispatch_with(
        "allow",
        SandboxMode::WorkspaceWrite,
        &[&allow],
        AdaptersHttpTransport::with_allowed_hosts(vec!["127.0.0.1".to_owned()]),
        None,
        &server.url("/x"),
    );

    assert_eq!(replies, vec!["OK 200 hello from loopback".to_owned()]);
    assert_eq!(server.count(), 1, "成功路径应该真的发了一次请求");
}

/// 只读档：**即使清单允许**也在授权判断之前拒，且不建 socket。
#[test]
fn read_only_refuses_before_authorization_and_never_dials() {
    let server = Loopback::start(b"should never be fetched".to_vec());
    let allow = format!("127.0.0.1:{}", server.port());

    let replies = dispatch_with(
        "readonly",
        SandboxMode::ReadOnly,
        &[&allow],
        AdaptersHttpTransport::with_allowed_hosts(vec!["127.0.0.1".to_owned()]),
        None,
        &server.url("/x"),
    );

    assert!(
        replies[0].contains("HBOT_HTTP_DENIED") && replies[0].contains("read-only"),
        "只读档必须先拒：{replies:?}"
    );
    assert_eq!(server.count(), 0, "只读档不该建 socket");
}

/// 超 `max_bytes`：按 `hbot-code` 的既有语义**报错**，不是悄悄截断。
///
/// 传输层把适配层的 `truncated` 映射成 `TransportError::TooLarge`，
/// `hbot-code` 再翻成 `HBOT_HTTP_FAILED` —— 半截正文不会交给模型代码。
#[test]
fn an_oversized_body_fails_instead_of_truncating() {
    let server = Loopback::start(vec![b'x'; 4096]);
    let allow = format!("127.0.0.1:{}", server.port());

    let replies = dispatch_with(
        "oversized",
        SandboxMode::WorkspaceWrite,
        &[&allow],
        AdaptersHttpTransport::with_allowed_hosts(vec!["127.0.0.1".to_owned()]),
        Some(64),
        &server.url("/big"),
    );

    assert!(
        replies[0].contains("HBOT_HTTP_FAILED"),
        "超限必须是失败：{replies:?}"
    );
    assert!(
        !replies[0].contains("OK "),
        "不能把截断的正文当成功交出去：{replies:?}"
    );
    assert_eq!(server.count(), 1, "请求发出去了，只是正文超限");
}
