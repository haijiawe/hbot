# hbot-desktop

> Tauri 桌面宿主：窗口、托盘、单实例、自启，以及项目 runtime 进程管理。

## 概述

桌面壳不打开业务库、不跑 adapter/sandbox。每个项目由一个 `hbot serve --project <root>` 子进程承载；壳层只保留应用级数据目录、项目进程表和当前项目指针。

业务命令仍只有一条路径：`dispatch` → active 项目的 WebSocket → `hbot-rpc` 的 `Dispatcher`。壳层只本地处理 `app_info` / `project_open` / `project_create`，其余命令原样转发。

## 关键文件

| 文件 | 做什么 |
|---|---|
| `src/lib.rs` | Tauri 入口、`DesktopHost`、`dispatch` 命令、事件泵、启动探针 |
| `src/project_runtime.rs` | `ProjectSupervisor`：拉起/停止 `hbot serve --project`、WS 客户端、ready 行与进程指标 |
| `src/runtime_job.rs` | 宿主生命周期绑定；宿主被强杀时收掉项目 runtime，避免孤儿进程 |
| `src/shell.rs` | 托盘、单实例、窗口生命周期 |
| `src/autostart.rs` | 开机自启（注册表 / LaunchAgent） |
| `src/crash.rs` | 崩溃捕获与本地报告 |
| `src/dpi.rs` | 窗口 DPI 与缩放 |
| `src/settings.rs` | 壳层设置（窗口尺寸、托盘行为） |
| `src/cli.rs` | 无窗口命令行入口（自启、诊断、托盘动作转发） |

## 启动顺序

1. Tauri 按 `tauri.conf.json` 建窗口（`frontendDist` 指向 `apps/web/dist`）。
2. `setup` 里确定应用级数据目录，创建 `DesktopHost` / `ProjectSupervisor`；**不打开任何 `hbot.db`**。
3. `project_open` 按需拉起该项目的 `hbot serve --project` 子进程，成功后切 active；切项目不杀旧项目。
4. 每个窗口一条事件泵：订阅 supervisor 的项目事件，按 active 过滤后 `emit` 到 `EVENT_CHANNEL`。

## 开发构建顺序

`cargo build -p hbot-desktop` 只构建壳；同目录的 `hbot.exe` 必须是最新 runtime，否则 supervisor 会按“当前 exe 同目录 `hbot.exe`”优先解析旧 sidecar，表现为新命令 `unknown variant`、驾驶舱把真实文件误报成“未创建”。开发时先构建 runtime，再启动壳：

```text
cargo build -p hbot-cli --bin hbot
cargo build -p hbot-desktop
target/debug/hbot-desktop.exe
```

自动化验收可给 WebView2 设置 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9223`，再用 Playwright `connectOverCDP('http://127.0.0.1:9223')` 连真实 WebView；这是调试入口，不改变产品行为，也不等于浏览器桥。

## 边界：能放什么 / 不能放什么

- **能放**：窗口、托盘、单实例、自启、事件泵、项目进程启停、PID/CPU/内存汇总、崩溃报告。
- **不能放**：业务库、adapter、sandbox、命令实现、业务规则、平台协议。
- 项目 runtime 的 sidecar 由 `scripts/build-desktop.mjs` 从 `target/release/hbot` 复制，`tauri.conf.json` 的 `externalBin` 负责打包。

## 上游与下游

- 上游：`hbot-core`（错误/路径）、`hbot-rpc`（Command/Event/DTO）。
- 下游：同目录的 `hbot` runtime sidecar（`hbot serve --project`）；WebView 通过 Tauri IPC 驱动。
- Web 侧订阅的事件通道名是 `hbot://event`，改名等于协议变更。

## 测试

- `cargo test -p hbot-desktop`：`dispatch_on`、项目 runtime 路径解析、WS 响应转换等单测。
- 安装/壳层行为靠 `scripts/verify-*.ps1` 与 `docs/spikes/S14-desktop-acceptance.md` 的装机验收。

## 已知限制

- 只有 Windows 装机验收过；macOS bundle 走 CI，但没有真机 GUI 测试。
- 手机端零行代码（`docs/08-multi-host.md` §7 有 R1–R6 阻碍清单）。
