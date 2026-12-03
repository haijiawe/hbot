# HBot Next

**Agent-first 的 bot IDE。** 你和 Agent 描述需求，它在多文件项目里写代码，你在 IDE 里审查 Diff、编辑、搜索、运行、调试；平台连接、消息队列、存储、沙箱由 Rust 运行时负责。产物是能在任何平台上线的 bot。

- 不是低代码画布，也不是通用 IDE：它只服务 bot 项目。
- 代码是唯一真源；Agent 的每次写入都是可审查的 Diff。
- 产品运行时**不含 Node**；生成代码是 TypeScript（多文件、相对 import），在 QuickJS 隔离区执行。
- 桌面 Tauri 2 宿主（窗口/托盘/项目进程管理），每个项目由 `hbot serve --project` sidecar 承载；Linux 后台复用同一个 runtime。

---

## 为什么重写

旧项目（Electron + Node，`E:\H Bot 制造`）不是废弃代码：类型检查与 6,395 个测试全过，质量闸门齐全。但它的边界是长期累积出来的：

- 单主进程承担迁移、SQLite、IPC、Agent、插件、MCP、窗口；
- 桌面与 headless 两套装配，headless 仍依赖 Electron；
- Agent 新旧两套循环并存；
- preload/IPC/渲染三处手写契约（309 通道、2,188 行类型）；
- 节点解释器 + 19 个 flow store slice + 事件 fire-and-forget，可靠性与性能都受限。

新目标是三平台桌面 + Linux 后台 + Agent 优先 + 低内存，继续在旧结构上改，成本高于重建。完整证据与不变量见 [`docs/00-assessment.md`](docs/00-assessment.md)。

---

## 技术栈

| 层 | 选择 |
|---|---|
| 核心 | Rust（stable，2024 edition），tokio |
| 工具链 | Rust 1.100.1 · Node 26.14.0 LTS · pnpm 12.25.1 · TypeScript 7.0.2 · Vite 8.4.1 · Vitest 5.1.2 |
| 桌面 | Tauri 2 宿主 + 项目 runtime sidecar（`hbot serve --project`） |
| UI | React 19 + TypeScript 7 + Vite 8 + Monaco + Zustand 5；CSS 变量主题（无 Tailwind） |
| 契约 | Rust DTO → `ts-rs` 生成 TS |
| Agent | Rust：循环、工具、审批、上下文、预算；可选设备工具 `read_screen`（OCR）、`operate_screen`（带目标进程的点击/移动/按下抬起/滚轮/输入/组合键/单键按住释放）、`read_log_tail`（日志尾部）；bot 代码侧同一套低层动作在 `ctx.device` |
| LLM | OpenAI 兼容 + Anthropic（`reqwest` + SSE） |
| Bot | Rust supervisor，每会话串行队列，持久化 inbound/outbound |
| 平台 | OneBot 11 + 通用 Webhook 优先，适配器 SDK 扩展到其他平台 |
| 生成代码 | 多文件 TypeScript（相对 import）→ 逐文件 SWC 去类型 → QuickJS 模块加载器 |
| IDE | **Bot 工作台八面**（首页 / 能力 / 设计文档 / 资源管理器 / 渠道 / 会话 / 作业看板 / 设置）+ Monaco 编辑器、文件树、搜索、问题、Diff 审查、运行/日志、插桩调试；外观参考 Mino 的浅色暖调（活动栏底部可切深色），壳/页面按 BotDeck 单壳迁移（32/32）。两者只作**前端参考**，不搬其 Node 后端或技术栈 |
| 存储 | SQLite（rusqlite bundled，WAL，单 writer） |
| 密钥 | Windows DPAPI（`agent.key`）；非 Windows 显式明文回退并在 UI 标 `file` |
| 打包 | Tauri bundler（NSIS / dmg / deb+AppImage） |

决策与取舍：[`docs/adr/0002-agent-in-rust.md`](docs/adr/0002-agent-in-rust.md)（取代 `0001`）。

---

## 架构一句话

```text
Tauri 2 桌面宿主
  ├─ ProjectSupervisor：项目列表 / 进程启停 / 事件汇聚
  └─ WebView：React IDE（文件树、Monaco、搜索、问题、Diff、运行/调试、日志）

每个项目：hbot serve --project <root>（独立进程，<project>/.hbot/hbot.db）
Linux：hbot serve --project（同一 runtime，本机 WS RPC，systemd）
```

消息主链路：**适配器 → 幂等落库 → 每会话有界队列 → QuickJS handler → 持久化 outbox → 发送**。
先落库再处理；每会话串行；队列满背压不丢。
去重分两层，别混成一句：**入库层 exactly-once**（同一 `(bot_id, external_id)` 只插一行）；**执行层 at-least-once**（崩溃窗口会把同一行再执行一次，产生外部副作用请按 `ctx.messageId` 判重）。

细节：[`docs/02-architecture.md`](docs/02-architecture.md)。

---

## 状态

| 项 | 状态 |
|---|---|
| 旧项目代码体检 | 完成（`docs/00-assessment.md`） |
| 技术栈 ADR | Proposed（`0002`；转 Accepted 还差 QuickJS 长跑、真 OneBot 网关、macOS 隔离） |
| 架构 / 目录 / 计划 / 闸门 / IDE | Draft，已按实现回填实测口径（`02`–`06`） |
| 代码 | **已落地 M0–M2 主体 + M3/M4/M5 绝大部分 + C6 设备能力窄版（Windows）+ M7 第 1–5.5 步全部（`ctx.kv` / `ctx.history` / `ctx.ai` / `onSchedule`（旧名 `onTimer`）/ `ctx.jobs` / `ctx.session` / `ctx.sql`）+ `ctx.send` / `ctx.notify` / `ctx.webhook`（`onWebhook`）+ `onStart` / `onStop` + `ctx.files` + `ctx.device.screen({ window })`（按窗口截图）**（`crates/` 下 17 个 crate + `xtask`，`apps/web` 可构建） |
| 前端 | **参考项目单壳迁移任务已闭环**：BotDeck 单壳四视图 + 10 个启动页 + 8 个工坊 surface + Agent / 设置 / 会话历史；`apps/web` 97 文件 1064 用例，真实 Tauri 桌面已验收。功能 1:1 对齐见 `docs/15-botdeck-parity-audit.md`；后端不由参考项目提供，留在 Rust 运行时（含声明式运行时插件与可选外部 Node 传输、进程模式与 `hbot.deploy/v1` 远端部署，见 `docs/16`） |
| 测试 | 最近一次本地全量 `cargo test --workspace --tests` 全绿（130 个测试目标 / 2574 passed / 31 ignored / 0 failed，`rustc 1.100.1`，2026-12-03）；CI 的 `rust` 两平台 `test` 也已通过（run `46066411950`）。`apps/web`：97 文件 1064 用例；详细计数见 `docs/05` 与报告附录 E |
| CI | GitHub Actions 历史全绿（`haijiawe/hbot`，2026-11-21 起 public）：许可证+README 提交 `1c2c9e4` 的 run `46068448290` 全部 success；此前 H-04 记录提交 `3e4587b` 的 run `46066411950` 也全绿。两轮都覆盖 `rust` 两平台、`web`、`gates`、`bundle (ubuntu)`、`bundle (windows, nsis)` 与 **`desktop verify (windows, headless)`**；`desktop-verify` 三条 `autostart` / `crash-report` / `single-instance` 全 PASS。`bundle (macos, dmg)` 默认 `skipped`（≠ 通过），需要 `workflow_dispatch` + `ENABLE_MACOS_BUNDLE=true` 且账号有 macOS runner 容量。2026-11-29 新增的 gitleaks / nightly / Linux deb+AppImage 与本地指标代码**尚未在远端跑过**，待推送到可触发 CI 的分支后补 run 记录。2026-12-03 的工具链升级（Rust 1.100.1 / Node 26.14.0 / pnpm 12.25.1）**也尚未推送触发远端 CI**，需补 run 记录 |
| 真机验证 | QQ 官方群/私聊被动回复已端到端跑通（`docs/spikes/S9-e2e-qq-official.md`）；Windows NSIS 安装包 9.14 MiB、安装冒烟 11/11；Windows 设备能力（截屏/原生 OCR/输入/多显示器）真机验证；DPI 声明 `unaware → per-monitor-v2` 实测；真实 NapCat 4.18.41 + Linux QQ 3.2.28 已登录，测试群完成 6 条真实入站冒烟 |
| 未完成 | M6 迁移/影子（缺测试账号）、云端执行宿主（`M9` 只剩真机那一半：`wss`/多客户端 token/备份/24h 验收）、Linux 安装包已实打但裸机 GUI 未跑、macOS 安装包/运行未跑（Linux systemd 已用 Docker Ubuntu 24.04 容器通过）、设备混合 DPI 跨屏拼图/中文以外的 OCR 语言包与手机宿主；H-05 第 4 项仍只完成 6 条真实冒烟，100 条/断网 30s/重投未做 |

> 本仓库**没有任何 Go 代码**（0 个 `.go` 文件、0 个 `go.mod`）。Go 只出现在 ADR 的候选对比表里，且未被采用；当前实现是 Rust（核心）+ TypeScript（仅 IDE 前端）。

---

## 文档地图

> 每个目录一份说明书：每个 `crates/*`、`xtask/` 与每个 `apps/web/src/features/*` 都有自己的 `README.md`，写清职责、关键文件、边界、上下游与测试；[`docs/README.md`](docs/README.md) 是文档目录的说明书。插件模型见 `docs/10-plugin-model.md`。

| 文件 | 内容 |
|---|---|
| [`docs/quickstart-desktop.md`](docs/quickstart-desktop.md) | **五分钟上手（桌面端）**：装包 → 新建项目 → 试跑 → 看到回复；接真 QQ 的最短路径 |
| [`docs/README.md`](docs/README.md) | **文档目录的说明书**：先读哪份、每份讲什么、什么该进 `docs/` |
| [`docs/00-assessment.md`](docs/00-assessment.md) | 旧项目实测证据、P0/P1、重写判定、验收不变量 |
| [`docs/01-requirements.md`](docs/01-requirements.md) | 用户场景、功能/非功能需求、MVP 范围、成功指标 |
| [`docs/adr/0001-tech-stack.md`](docs/adr/0001-tech-stack.md) | 历史决策（Superseded，不据此实施） |
| [`docs/adr/0002-agent-in-rust.md`](docs/adr/0002-agent-in-rust.md) | **当前决策**：Rust 单核、无 Node、QuickJS 沙箱 |
| [`docs/02-architecture.md`](docs/02-architecture.md) | 进程、边界、消息链路、Agent、沙箱、存储、安全、预算 |
| [`docs/03-directory.md`](docs/03-directory.md) | 目录、命名、依赖规则、改哪里、Agent 工作流 |
| [`docs/04-implementation-plan.md`](docs/04-implementation-plan.md) | M0–M6、出口标准、parity、风险、切换/回滚 |
| [`docs/05-quality-gates.md`](docs/05-quality-gates.md) | 一条命令、闸门、测试分层、性能预算、CI |
| [`docs/06-ide.md`](docs/06-ide.md) | **IDE 设计**：布局、编辑器、Agent Diff、运行/调试、搜索、性能 |
| [`docs/07-bot-runtime-blueprint.md`](docs/07-bot-runtime-blueprint.md) | **起 bot 的架构蓝图**：三层分离、6 组能力、四类 bot 缺什么、状态/定时/作业、设备能力（C6）三道闸、网关顺序 |
| [`docs/08-multi-host.md`](docs/08-multi-host.md) | **多宿主与运行位置**：桌面/无头/手机能力矩阵、iOS/Android 后台真相、本机/局域网/云端四档、npm 打包、移动端风险 |
| [`docs/09-device-capability.md`](docs/09-device-capability.md) | **设备能力实现设计**（Draft）：两个消费者一份闸、库表、三层闸落点、`DeviceBackend`、Windows 抓屏/注入选型、会话状态机、契约增量、窄版 vs 完整版 |
| [`docs/14-per-bot-process.md`](docs/14-per-bot-process.md) | **A 路线**：一个项目一个文件夹、一个 `.hbot/hbot.db`、一个 `hbot serve --project` runtime 进程；桌面宿主不打开业务库 |
| [`docs/16-runtime-plugins-process-and-deploy.md`](docs/16-runtime-plugins-process-and-deploy.md) | 运行时插件、进程模式与 `hbot.deploy/v1` 部署边界 |
| [`docs/17-mvp-acceptance-evidence.md`](docs/17-mvp-acceptance-evidence.md) | MVP 验收证据与当前通过/未通过项 |
| [`docs/18-game-runtime-shared-layer.md`](docs/18-game-runtime-shared-layer.md) | **游戏运行时共享层设计**（未实现）：帧流、相对鼠标、动作调度、本地 IPC、`GameProfile`、adapter 边界；行为树不做主循环；只狼 P0 |
| [`docs/plans/2026-11-28-game-runtime-execution.md`](docs/plans/2026-11-28-game-runtime-execution.md) | **共享层执行计划**（未开工）：M0–M8、验收指标、停工条件、只狼/蔚蓝/鬼泣 5/街霸 6 训练模式测试矩阵 |
| [`docs/pitfalls.md`](docs/pitfalls.md) | **踩过的坑全表（176 条，编号稳定）**：旧项目的证据 + 新仓库自己实测的坑，AGENTS.md §7 只留摘要 |
| [`docs/adr/0004-one-core-three-hosts.md`](docs/adr/0004-one-core-three-hosts.md) | 决策：一个核心三宿主、手机不做完整 IDE、为什么 QuickJS 对 iOS 也成立 |
| [`docs/adr/0005-capability-ceiling-and-device-grant.md`](docs/adr/0005-capability-ceiling-and-device-grant.md) | 决策：能力上限不砍、默认全关、逐项授权（含键鼠注入的三层闸） |
| [`docs/adr/0006-execution-backend.md`](docs/adr/0006-execution-backend.md) | 决策：运行位置可选（本机/局域网/云端）、单一写者、换位置靠搬家不靠热迁移 |
| [`docs/spikes/`](docs/spikes/) | 实测记录（内存、QuickJS、启动、打包、QQ 官方握手、**QQ 真机端到端**、性能预算） |
| [`docs/HANDOFF.md`](docs/HANDOFF.md) | **交接快照**：决策权、工作方式、六道闸门、已完成/剩余、外部依赖（不是真源，冲突以 `AGENTS.md` 与 `04` 为准） |
| [`AGENTS.md`](AGENTS.md) | Agent/新人入口：规则、地图、命令、坑 |
| [`_research/`](_research/) | 旧项目四份只读审查原始证据（不是产品文档） |

---

## 目录

```text
crates/            Rust workspace：core / contract / store / agent / code / bot / workspace /
                   adapters / rpc / cli / desktop / command / device / replay / bench / parity / redteam
                   （+ xtask）
apps/web/          React IDE（generated/ 由 Rust 生成）
docs/              设计与决策（00 体检、01 需求、ADR、02 架构、03 目录、04 计划、05 闸门、
                   06 IDE、07 bot 能力蓝图、08 多宿主与运行位置、spikes 实测、security 红队）
scripts/           闸门、打包、真机验证脚本
packaging/         systemd / logrotate 部署物
examples/          三个可直接跑的示例项目（chat / game / support，无平台凭据）
AGENTS.md          Agent 入口
```

规则与“改 X 去哪”：[`docs/03-directory.md`](docs/03-directory.md)。

---

## 示例项目

`examples/` 下有三个可以直接跑的最小项目，各钉住一组能力（都**不含平台凭据**，用本地平台）：

| 目录 | 能力 |
|---|---|
| [`examples/chat`](examples/chat/) | `ctx.kv` + `ctx.history` + `ctx.ai.complete` |
| [`examples/game`](examples/game/) | `ctx.sql` + `onSchedule` |
| [`examples/support`](examples/support/) | `onWebhook` + `ctx.session.prompt` + `ctx.notify` |

```bash
cargo run -q -p hbot-cli -- check examples/chat   # 清单 + 编译 + hbot.d.ts 契约
```

它们由 `crates/hbot-cli/tests/examples.rs` 逐个跑体检，`cargo xtask gen` 刷新各自的
`hbot.d.ts`。仓库根的 `projects/` 相反：那是本机夹具，`.gitignore` 整目录忽略 ——
`bots.json` 里有真实平台 token。

---

## 命令

```bash
# 静态闸门（与 CI 同一套，Windows 本地全部实跑过）
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -q -p xtask -- gen --check   # 契约生成物是否漂移（51 个文件 + 3 个示例的 hbot.d.ts）
cargo run -q -p xtask -- deps          # 依赖方向（18 个 crate，59 条内部边；含 xtask）
pnpm --dir apps/web run check          # tsc + IPC 无 any + vitest + vite build + 预算

# 运行
cargo run -p hbot-cli -- serve --bind 127.0.0.1:0 --token <tok> --data-dir <dir>
cargo run -p hbot-cli -- new <项目目录> --preset crm-desk   # 按 Bot 类型 preset 建项目
cargo run -p hbot-cli -- new <项目目录> --template chat     # 或按架构模板建项目
cargo run -p hbot-cli -- presets --json                     # 列出全部 preset 元数据
cargo run -p hbot-cli -- check <项目目录>          # 解析 hbot.json + 真跑 SWC 编译
cargo run -p hbot-cli -- replay <项目目录> --bot <id>   # 回放历史入站，退出码 0/1/2
cargo run -p hbot-desktop                          # 桌面端（需要 apps/web/dist）
pnpm --dir apps/web dev                            # 纯浏览器模式（mock 后端）

# 打包（Windows）
node scripts/build-desktop.mjs
cargo tauri build --bundles nsis
node scripts/smoke-nsis-install.ps1                # 安装/卸载冒烟
```

> `cargo xtask …` 不是 cargo 别名，正确写法是 `cargo run -p xtask -- …`。

---

## 非目标

节点画布、插件市场、旧格式/旧插件兼容、多用户、SSH/终端/git 客户端、语音视频、扩展市场、远程开发、MCP（MVP 后）。

---

## 内存与性能

目标（内存口径 = 进程树 private commit，**不是** WorkingSet，理由见 [ADR-0002](docs/adr/0002-agent-in-rust.md) §4）：桌面整机 < 260 MB，核心 < 60 MB，每 bot < 6 MB。

**已实测**（2026-11-16，i5-14600KF / Win11 / Defender 开）：核心 3.4 MB、每 bot 0.10 MB、每 QuickJS isolate 0.30 MB、桌面整机 private 中位 **206 MB**（其中 Rust 主进程 13.9 MB，WebView2 子进程 191.6 MB）、`hbot.exe` 18.05 MiB、NSIS 安装包 9.14 MiB。

**冷启动要分两个口径，别混**：无头 `hbot serve` 到 ready **36.4 ms 中位 / 50 ms p95**（n=7，达标）；桌面到窗口可交互 **525 ms**、到 IPC 首次可用 **1049 ms**（预算 1500 ms，达标）。这两个数的时间都花在 Tauri/WebView2 初始化上，不是 SQLite。数据见 [`docs/spikes/S0-memory.md`](docs/spikes/S0-memory.md)、[`S2-tauri.md`](docs/spikes/S2-tauri.md)、[`S11-headless-startup.md`](docs/spikes/S11-headless-startup.md)。

---

## 许可

**Apache License 2.0**（全文见 [`LICENSE`](LICENSE)）。

- 允许：商用、修改、分发、私有部署；不需要联系作者或支付授权费。
- 条件：保留版权与许可证声明；修改过的文件标注改动；如项目附带 `NOTICE`，分发时一并保留；不使用作者商标。
- 专利：贡献者授予明确的专利许可；对项目发起专利诉讼会终止该授权。
- 这是 OSI 认可的开源许可证。2026-11-29 起本仓库使用 Apache-2.0；此前按 PolyForm Noncommercial 发布的副本仍按当时条款。

`SPDX-License-Identifier: Apache-2.0`

