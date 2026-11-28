# hbot-rpc

> UI 协议与应用层入口：Command/Event DTO、dispatch、WS 服务，以及所有能力的宿主侧装配。

## 概述

桌面壳、无头 `hbot serve`、CLI 都进同一个 `Dispatcher::dispatch` —— 所以"桌面能做的事后台做不了"这种分叉在本项目里不存在。
契约唯一真源在 `crates/hbot-contract/src/dto/`（`command.rs` / `event.rs` / `common.rs` 及其 `common/` 子模块）；本 crate 通过 `pub use hbot_contract::{dto, ts}` 保持 `hbot_rpc::dto` / `hbot_rpc::ts` 路径。TS 由 `hbot-contract/src/ts/` 生成到 `apps/web/src/generated/`（`cargo xtask gen`）。

## 目录

- [关键文件](#关键文件)
- [能力是怎么装配起来的](#能力是怎么装配起来的)
- [边界：能放什么 / 不能放什么](#边界能放什么--不能放什么)
- [上游与下游](#上游与下游)
- [测试](#测试)
- [扩展点](#扩展点)
- [已知限制](#已知限制)

## 关键文件

| 文件 | 做什么 |
|---|---|
| `crates/hbot-contract/src/dto/` | 契约真源：命令、事件、按域拆开的公共类型；本 crate re-export |
| `src/dispatch.rs` | 唯一入口：鉴权后的命令分发与错误映射 |
| `src/ws.rs` | 后台模式：auth、限流、背压、`event_sink` |
| `src/app/mod.rs` | `AppState::open`：数据目录、`Store`、`EventBus`、bot 注册表、shutdown。**`app` 模块本身 `pub(crate)`**；根只 re-export `AppState` / `EventBus` / `UuidIds` |
| `src/test_support.rs` | **只在 `test-support` feature 下存在**的测试入口：显式放行 `runtime` / `agent::config` / `debug` / `ids` / `bots::running_bot` 与临时目录夹具；生产依赖拿不到 |
| `src/app/handlers/` | 每组命令一个文件：`bots` / `files` / `agent` / `debug` / `device` / `replay` / `system` |
| `src/app/agent/` | Agent 装配：生产公开面只有 `AppState` 的只读查询（如 `agent_is_busy`）；`AgentManager` 以及 `approvals` / `edits` / `ledger` / `session` / `prompt` / `sink` / `turn` / `log` 都是 crate 私有，`config`（`FileConfig` 加载门面；provider 环境变量与 `agent.json` 合并/校验、沙箱档/命令白名单/RT-05 解释器判据、会话保留）只经 `test_support` 对测试放行；`log/format.rs`（参数/输出/失败行格式与截断）、`log/sink.rs`（`RunLogSink` 与 `Store`/测试用 `Null` 落点；脱敏直接调用 `hbot-core::redact`，不对外 re-export）；`session/` 拆成 `mod.rs`（状态）/ `writer.rs`（异步落盘）/ `registry.rs`（进程级表）/ `tests.rs` |
| `src/app/runtime/sandbox_handler/` | 最大的一处：把消息 / 定时器 / 作业 / 等待恢复派发进 isolate，并回收回复与日志 |
| `src/app/runtime/{send,state,ai,jobs,waits,sql,net}.rs` | 每个能力的宿主端口实现（相对路径 → 项目根内 → 落库 / 入队） |
| `src/app/runtime/config/` | `bots.json` 解析：`mod.rs`（`BotConfig`/`DeclaredBot`）、`reader.rs`（启动严格读取）、`declared.rs`（列表展示）、`schema.rs`（serde）、`warnings.rs`（未知字段告警） |
| `src/app/runtime/files/` | 文件后端：`mod.rs`（`ProjectFiles`/`FileStore`）、`quota.rs`（配额账本）、`paths.rs`（根内解析）、`lines.rs`（行范围读写） |
| `src/app/runtime/{onebot,qq,local}.rs` | `BotAdapter` 的具体实现（`local` 把回复写进 run log） |
| `src/app/runtime/fingerprint_cache.rs` | 项目指纹（含 `hbot.json`）与热重载节流 |
| `src/app/device/` | 设备能力的判据实现：`mod.rs` 登记表字段/构造/访问器，`session.rs` 生命周期，`gate.rs` 四步闸门，`agent_auth.rs` Agent 工具授权，`agent_backend.rs` 会话后端包装，`policy.rs` 清单与 effective 集合，`settings_watch.rs` 到期 tick/热载；另有 `capabilities`、`grants`、`settings`；授权用例在 `tests.rs` |
| `src/webhook.rs` | 入站 HTTP 端口（`C1.webhook`） |

## 能力是怎么装配起来的

`AppState::start_bot` → `SandboxHandlerConfig` → `SandboxHandler::new`（**每个字段只能从 config 取**，写 `None` 会静默丢掉能力）→ `worker()` 里调 `sandbox.set_*`。
新增能力要同批改五处：`SandboxHandlerConfig` 字段 / `new()` / `worker()` / `start_bot` 字面量 / `crates/hbot-parity/tests/support/mod.rs` 字面量（`AGENTS.md` 坑 66）。

## 边界：能放什么 / 不能放什么

- **能放**：参数校验、编排、端口实现、错误映射。
- **不能放**：业务规则（判据在 `hbot-core`）、UI 组件、平台协议细节（`hbot-adapters`）。

## 上游与下游

- 上游：几乎所有实现 crate（core/store/workspace/code/bot/adapters/agent/command/device/replay）+ `hbot-contract`。
- 下游：`hbot-desktop`（Tauri 壳）、`hbot-cli`（`serve`）。

## 测试

39 个 test target，是本仓最多的一处：`tests/*_capability.rs` 按能力分文件（`send` / `jobs` / `session` / `timer` / `state` / `crash`…），每个文件自带一套 TempDir + `AppState::open` + `Dispatcher` 夹具。
测试不再直接摸 `hbot_rpc::app`：`AppState` / `UuidIds` 走根导出，内部类型走 `hbot_rpc::test_support`。该模块由 `test-support` feature 控制；本 crate 的 dev-dependency 自引用与 `hbot-parity` / `hbot-redteam` 的 dev feature 只在测试构建打开，生产 lib 看不到。
端到端测试要断言"真的派发到了 isolate"，所以失败往往先表现为超时而不是断言失败；`wait_for` 的轮询上限要留够。

## 扩展点

新增 Command 见 `AGENTS.md` §8：`hbot-contract/src/dto/command.rs` → `app/handlers/*` 实现 → `dispatch.rs` 分支 → `cargo xtask gen` → web 消费点。

## 已知限制

- 每个项目 runtime 单进程；项目内多 Bot 共用一个库/进程，跨项目进程协调不在本 crate。
- 桌面与无头共用一套状态，因此同一数据目录不能被两个进程同时打开写（SQLite 锁会挡住，但不是优雅降级）。
