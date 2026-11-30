# 03 目录与命名（人与 Agent 共用）

- 状态：Draft（与 [ADR-0002](adr/0002-agent-in-rust.md) 对齐）
- 日期：2026-11-16
- 目标：一个新人或一个 Agent，**只看路径就能判断该去哪改**；不靠记忆、不靠口头约定。

**每个目录一份说明书**：`crates/*`、`xtask/` 与 `apps/web/src/features/*` 下都有 `README.md`，写清职责、关键文件、边界、上下游与测试；`docs/` 本身也有一份 [`README.md`](README.md) 讲清哪份文档讲什么。本文件讲的是跨目录的规则与依赖方向。插件与组合根模型见 [`docs/10-plugin-model.md`](10-plugin-model.md)。

---

## 1. 顶层

```text
HBot-Next/
  crates/                 Rust workspace（产品运行时；17 个包）
  apps/
    web/                  React UI（只在这里写 TypeScript 业务代码）
  examples/               可直接跑的示例项目（chat / game / support）
  packaging/              systemd / logrotate 等部署物
  docs/                   设计与决策（本目录）
  scripts/                验证、构建、打包入口（不含业务逻辑）
  xtask/                  开发期工具（代码生成、依赖检查、基准）
  .github/workflows/      CI
  Cargo.toml              workspace 根
  AGENTS.md               Agent 入口规则
  README.md               人看的产品与文档地图
```

**没有 `packages/`，没有 `src/` 大平层，没有第二个 `main`。** 包层只在需要独立发布时才建；当前不需要。跨 crate 测试放在 `crates/hbot-parity` / `crates/hbot-redteam`，不设根 `tests/`。

---

## 2. Rust workspace

```text
crates/
  hbot-core/             领域模型 + 端口 trait + 错误 + ID；不依赖任何其他 crate
  hbot-contract/         UI 协议唯一真源：Command/Event DTO + TypeScript 生成器；只依赖 core
  hbot-store/            SQLite 实现、迁移、repository
  hbot-agent/            Agent 循环、prompt、工具、审批、插件、LLM provider
  hbot-code/             生成代码：manifest、SWC 编译、QuickJS 运行时、模板资源、宿主 API
  hbot-bot/              平台无关的 bot supervisor、会话队列、outbox、去重
  hbot-workspace/        项目文件、路径守卫、原子写、全局搜索
  hbot-command/          受控命令执行：进程树隔离、程序清单、cwd/env 守卫、输出上限（只依赖 hbot-core）
  hbot-roleplay/         角色扮演提示词编译器：角色卡/世界书/宏/长期记忆/正则改写/token 预算（纯函数，不依赖任何内部 crate）
  hbot-device/           设备执行端口：截图、输入、窗口、剪贴板、OCR（当前只有 Windows 实现）
  hbot-replay/           回放内核：按历史 inbound 重跑 handler 并比对出站（依赖 core/store/code/bot/workspace）
  hbot-adapters/         OneBot 11 / QQ 官方 / 本地试跑、消息归一化、受限 HTTP、TLS/心跳
  hbot-rpc/              dispatch、WS 服务、应用层编排（DTO/TS re-export 自 hbot-contract）
  hbot-cli/              `hbot` 二进制：serve / check / replay / fixture / token
  hbot-desktop/          Tauri 宿主、项目进程管理、窗口、托盘、单实例、自启、崩溃报告
  hbot-bench/            性能预算手测台
  hbot-parity/           跨 crate 行为回归（只有 tests/）
  hbot-redteam/          红队夹具（只有 tests/ + 夹具库）
  xtask/                 代码生成、依赖检查、基准入口（不属于产品）
```

### 2.1 依赖方向（硬规则）

```text
hbot-cli / hbot-desktop        （宿主/二进制：装配与传输）
            │
         hbot-rpc ───────── hbot-contract
            │
  hbot-store / hbot-code / hbot-bot / hbot-agent /
  hbot-workspace / hbot-adapters / hbot-command / hbot-device / hbot-replay
            │
        hbot-core              （实体 + 端口 + 错误）
```

精确的允许边只有一份：`xtask/src/deps.rs` 的 `ALLOWED`；`cargo xtask deps` 会拒绝任何不在表里的依赖。自引用 dev-dependency（如 `hbot-rpc` 给自测打开 `test-support`）不是跨 crate 边，闸门会跳过；普通自依赖本来就会被 Cargo 拒绝。

1. `hbot-core` 只依赖通用库（serde、thiserror、uuid 等），**不依赖 workspace 内其他 crate**。
1.1 `hbot-contract` 只依赖 `hbot-core`：Command/Event DTO 与 TS 生成器不依赖任何实现 crate；`hbot-rpc` re-export 它，反向禁止。
2. `hbot-agent` 允许依赖 `hbot-core` / `hbot-workspace` / `hbot-code` / `hbot-command`；不依赖 `hbot-bot` / `hbot-rpc` / `hbot-desktop`。
3. `hbot-bot` 只依赖 `hbot-core` + `hbot-store`；`hbot-code` 只依赖 `hbot-core`。
4. `hbot-workspace` 只依赖 `hbot-core`；当前只实现文件读取/写入与搜索，监听、符号大纲、WorkspaceEdit、sourcemap 仍是规划（见 §2.2 末尾），不要按现状引用。
5. `hbot-adapters` 只依赖 `hbot-core`；`hbot-command` / `hbot-device` 也只依赖 `hbot-core`，不得 import 具体服务 crate。
5.1 `hbot-command` 实现 `hbot_core::ports::CommandRunner`，**不许**认识 `hbot-agent`；平台差异用 `cfg` + 自写 FFI，不引入第三方 crate。
5.2 `hbot-replay` 依赖 `hbot-core` + `hbot-store` + `hbot-code` + `hbot-bot` + `hbot-workspace`，
   **不许**依赖 `hbot-rpc`/`hbot-cli`/`hbot-desktop`。它接收**调用方给的 `&Store`** 而不是自己去猜库路径：
   所有调用方（CLI 回放、桌面项目 runtime、无头项目 runtime）都读 `<project>/.hbot/hbot.db`；
   项目文件夹就是运行/数据边界（A 路线，`docs/14-per-bot-process.md`）。
- **端口由消费方定义**：`hbot-bot` 声明 `trait BotAdapter`，`hbot-adapters` 只提供具体平台实现；桥接放在组合根 `hbot-rpc/src/app/runtime/`（onebot / qq / webhook 等）或 `hbot-cli`，不放 bot、也不放 adapters。
6. `hbot-rpc` 允许依赖 `hbot-core` / `hbot-contract` / `hbot-store` / `hbot-code` / `hbot-workspace` / `hbot-adapters` / `hbot-bot` / `hbot-agent` / `hbot-command` / `hbot-device` / `hbot-replay` / `hbot-roleplay`，但只做参数校验、编排、错误映射；业务规则不下沉。
7. `hbot-desktop` 只依赖 `hbot-core` + `hbot-rpc`；业务库、adapter、sandbox 都在项目 runtime 子进程，不在宿主里。
9. **ID 只有一份**：`hbot-core::ids`。`hbot-store` 重导出 core 的 ID 类型，不自己定义。
10. **行级 DTO 与领域实体分层**：`hbot-store` 出的是行级 DTO（`config_json: String`、`enabled: bool` 这类落库形状），`hbot-core::domain` 是领域实体；两者之间的 `row_to_domain` 映射放在**使用方**（`hbot-bot`/`hbot-rpc`），不放 store、也不放 core（store 不认识领域规则，core 不认识 SQL）。
11. **写 inbound 前必须有 bot 行与会话行**（外键开着，`PRAGMA foreign_keys=ON`）；适配器落地顺序固定 `bot → conversation → inbound → 入队`，顺序错了就是 `FOREIGN KEY constraint failed`。
12. **`xtask` 是开发期工具**，只许依赖 `hbot-contract` / `hbot-core` / `hbot-code`（代码生成要读契约与 `dts.rs`）；产品 crate 一律不许依赖它，也不许把它塞进运行时。

### 2.2 每个 crate 的内部结构

```text
hbot-core/src/
  lib.rs
  domain.rs ports.rs errors.rs ids.rs paths.rs redact.rs
  command.rs debug.rs device.rs
  bot_*.rs            生成代码可用的领域类型与端口（ai/egress/file/jobs/lifecycle/session/sql/state/timer/webhook）

hbot-contract/src/
  lib.rs
  dto/               mod.rs command.rs event.rs common.rs common/{agent,bot,event,project,runtime,settings,studio,transport}.rs
  ts/                mod.rs + render.rs（TypeScript 契约生成）

hbot-store/src/
  lib.rs
  db/                 连接、PRAGMA、单 writer 线程
    mod.rs            句柄、通道、连接池、连接生命周期
    ops.rs            StoreOp 枚举（写与有序读共用）
    thread.rs         db 线程主循环
    api/              按域拆的 impl Store（bot/conversation/device/files/history/inbound/inspection/jobs/kv/log/outbound/project/system/waits）
  migrations/         0001..0011（include_str! 编译进二进制，只增不改）
  repositories/       project bot conversation inbound outbound log device kv files_usage waits jobs history alerts
  mappers.rs models.rs bot_sql.rs project_migration.rs startup_trace.rs error.rs ids.rs

hbot-agent/src/
  lib.rs loop.rs prompt.rs gateway.rs approvals.rs edits.rs cancel.rs plugins.rs
  provider/           openai.rs anthropic.rs reqwest.rs mod.rs
  tools/              fs.rs shell.rs http.rs search.rs device.rs input.rs log.rs mod.rs

hbot-code/
  src/
    lib.rs manifest.rs compile.rs dts.rs limits.rs modules.rs permissions.rs
    ai.rs dispatch.rs file.rs http.rs instrument.rs jobs.rs send.rs session.rs sql.rs state.rs timer.rs base64.rs error.rs
    runtime/          isolate/（mod/worker/hooks/event/loader）、host_api.rs、debug_host.rs、device_api.rs 以及 ai/file/jobs/send/session/sql/state 各宿主面
    device/           gate.rs mod.rs
  templates/          main/ chat/ community/ workflow/ project/ 资源（include_str!）

hbot-bot/src/
  lib.rs bot.rs adapter.rs handler.rs queue.rs outbox.rs dedupe.rs event.rs event_json.rs ids.rs store_ops.rs supervisor.rs

hbot-workspace/src/
  lib.rs project.rs files.rs search.rs

hbot-command/src/
  lib.rs runner.rs probe.rs program.rs path.rs env.rs output.rs limits.rs cache.rs child.rs sha256.rs
  containment_*.rs confinement_*.rs landlock.rs

hbot-adapters/src/
  lib.rs http.rs normalize.rs heartbeat.rs clock.rs error.rs tls.rs
  platforms/        onebot/ qq/ local/

hbot-rpc/src/
  lib.rs dispatch.rs ws.rs webhook.rs test_support.rs（仅 test-support feature）
  app/               应用层：AppState、命令处理与业务服务；**app 模块本身 `pub(crate)`，根只导出 AppState/EventBus/UuidIds**
    handlers/        Command → 参数校验 → service 调用（不写业务规则）
    runtime/         bot 沙箱装配、消息与生命周期
    runtime/config/  `bots.json` 解析（mod/reader/declared/schema/warnings/tests）
    runtime/files/   文件后端（mod/quota/paths/lines/tests，按配额/路径/行编辑拆开）
    device/ services/ state/ ai/ debug/
    agent/            Agent 装配（mod=门面/字段/re-export，AgentManager=生命周期/会话/审批访问器（crate 私有），config=agent.json 加载与 provider/sandbox/retention 解析（config/ 子模块）；approvals/edits/ledger/session/prompt/sink/turn/log 均为 crate 私有装配细节，log/ 子模块：format 行格式/sink 落库；脱敏统一走 hbot-core::redact）
    agent/session/   会话状态 + 持久化 + 进程级 registry（mod/registry/writer/tests）
    device/          登记表与授权闸门（mod=字段/构造/访问器，session=grant/revoke/status/sweep，gate=DeviceGate，agent_auth=Agent 工具授权，agent_backend=会话后端包装，policy=清单与 effective 集合，settings_watch=tick/热载；另有 capabilities/grants/settings；授权用例在 tests.rs）
  （dto/ts 已移到 hbot-contract；lib.rs 用 pub use 保持 hbot_rpc::dto / hbot_rpc::ts 路径）

hbot-device/src/
  lib.rs windows/ unsupported.rs png.rs
    windows/         mod=WindowsBackend/能力探测/win32_probe；display=显示器/DPI；capture=截图；ocr=OCR；input=输入；window=窗口枚举；clipboard=剪贴板；tests=Windows 单测

hbot-replay/src/
  lib.rs fixture.rs

hbot-cli/src/
  main.rs lib.rs cli.rs serve.rs check.rs replay.rs fixture.rs token.rs project_lock.rs version.rs

hbot-desktop/src/
  lib.rs             Tauri 入口、DesktopHost、dispatch、事件泵
  project_runtime.rs ProjectSupervisor：拉起/停止 hbot serve --project
  runtime_job.rs     宿主生命周期绑定与孤儿进程回收
  shell.rs           托盘、单实例、窗口生命周期
  autostart.rs crash.rs dpi.rs settings.rs cli.rs

hbot-bench/src/       lib.rs main.rs harness.rs *_bench.rs
hbot-parity/tests/   跨 crate 行为回归（无 src/）
hbot-redteam/src/     lib.rs + tests/ 红队夹具
xtask/src/            main.rs deps.rs
```

这张树只列职责入口；完整文件清单以实际目录为准。以下能力**尚未实现**，不能按现状引用：`hbot-workspace` 的文件监听、符号大纲、WorkspaceEdit 冲突检测、sourcemap 映射。要补这些能力，先落 crate 模块、加测试，再更新本节。

`hbot-adapters` 不存密钥、也不提供通用文件系统：secret 在 `hbot-rpc/src/app/services/secret.rs`，webhook 入口在 `hbot-rpc/src/webhook.rs`。

新增文件先问：**它属于哪个 crate 的哪个职责？** 答不上来就不要建。

---

## 3. React UI

```text
apps/web/
  index.html
  src/
    app/            botdeck-shell.tsx、botdeck-header/sidebar/status-bar、错误边界、视图分派
    features/       15 个目录，一目录一个 README
      explorer/ editor/ search/ problems/ agent/ run/ debug/ replay/
      device/ settings/ command-palette/
      hub/          启动台（项目/模板/设置入口）
      studio/       工坊（模板库、角色库、蓝图、评测等 surface；角色库在 role-library.tsx）
      tryrun/       试跑与本地平台注入
      workbench/    Bot 工作台六面
    components/     跨 feature 的通用组件（少而稳）
    lib/
      ipc.ts            唯一 UI IPC 入口（dispatch / 事件订阅 / 命令类型）
      command-registry.ts 73 条命令到 wire 的静态表（wire 名按 key 归一）+ 入参/出参编译闸门
      ipc-tauri.ts      Tauri 适配：invoke + hbot://event（仅 7 条 custom 形状）
      ipc-mock.ts       浏览器内存后端：73 条 MOCK_HANDLERS + 薄分发（仅 dev/无 Tauri）
      mock-state.ts     mock 的可变状态、演示数据与读模型（handler 从这里取状态）
      layout.ts keybindings.ts log.ts focus-trap.ts
      monaco/           初始化、worker、主题、TS 配置
    stores/
      workspace-store.ts agent-store.ts run-store.ts
      debug-store.ts device-store.ts search-store.ts tryrun-store.ts
    generated/      由 Rust ts-rs 生成，禁止手改
    styles/
```

规则：

- **一个 feature 一个目录**；feature 内可以有自己的 components/hooks/types；每个 feature 至少一份 README。
- 跨 feature 复用先进 `components/` 或 `lib/`，禁止 feature 之间互相 import 内部文件。
- `workspace` / `agent` / `run` 是主 store；`debug` / `device` / `search` / `tryrun` 是局部状态。禁止一个 store 直接调另一个的 setter，跨域走命令或事件。
- UI 不直接读写磁盘、不直接 `fetch` 后端；文件操作与 API 都经 `ipc.ts`。
- 全局搜索、文件监听、诊断计算在后端；UI 只渲染结果与发命令。
- 新面板默认 `lazy`；Monaco、Diff、调试面板等重依赖必须动态 import。
- `layout.ts` 与 `keybindings.ts` 是唯一真源；组件不得写死宽度或快捷键。

---

## 4. 命名

| 对象 | 规则 | 例 |
|---|---|---|
| crate | kebab-case | `hbot-agent` |
| Rust 文件/模块 | snake_case | `host_api.rs` |
| Rust 类型 | PascalCase | `MessageContext` |
| Rust 函数/变量 | snake_case | `spawn_bot` |
| TS 文件 | kebab-case | `approval-card.tsx` |
| React 组件 | PascalCase | `ApprovalCard` |
| hook | `use-` 前缀文件，`useX` 导出 | `use-bot-status.ts` |
| Command 变体 | PascalCase，序列化 snake_case | `BotStart` → `bot_start` |
| Event 名 | 点分小写 | `agent.delta` |
| SQL 表/列 | snake_case 单数 | `inbound`、`bot_id` |
| 迁移 | `NNNN_topic.sql` | `0002_add_runs.sql` |
| 文档 | `NN-topic.md` | `03-directory.md` |
| ADR | `NNNN-topic.md` | `0002-agent-in-rust.md` |
| 测试 | 与被测同名 + `_test` / `.test.ts` | `queue_test.rs` |

禁止：`I` 前缀接口、`Utils`/`Helpers` 大杂烩、`Manager` 作为万能后缀（除非确实是生命周期管理者，如 `Supervisor`）、无意义缩写。

---

## 5. 单一真源（只准有一份）

| 事实 | 唯一位置 |
|---|---|
| Command / Event / 错误码 | `crates/hbot-contract/src/dto/` → 生成 `apps/web/src/generated/` |
| 宿主 API 类型 | `crates/hbot-code/src/dts.rs` → 生成 `hbot.d.ts` |
| DB schema | `crates/hbot-store/src/migrations/*.sql` |
| 平台协议 | `crates/hbot-adapters/src/platforms/*` |
| 工具定义 | `crates/hbot-agent/src/tools/*` + 一处注册表 |
| 沙箱档位与审批规则 | `crates/hbot-agent/src/approvals.rs` |
| 生成代码权限 | `hbot.json` schema（`hbot-code/src/manifest.rs`） |
| 性能预算 | `docs/05-quality-gates.md` |
| IDE 布局 | `apps/web/src/lib/layout.ts` |
| 快捷键 | `apps/web/src/lib/keybindings.ts` |
| IDE 命令清单 | `crates/hbot-contract/src/dto/`（Command）+ `apps/web/src/lib/ipc.ts`、`ipc-tauri.ts`、`ipc-mock.ts` |
| 平台能力矩阵 | `crates/hbot-adapters/src/platforms/capabilities.rs` |
| 目录规则 | 本文件 |

**任何“第二份契约”都是 bug**：手写 TS DTO、复制 SQL、在 UI 里重写工具列表，都不允许。

---

## 6. 文件与函数体量

- 文件：软 400 行、硬 800 行；超过要拆，或写明分类（数据表/装配/单事务）。
- 函数：软 60 行、硬 120 行；超过要拆。
- 不按行数评判“复杂度”；看是否**一次修改只碰一件事**。
- 禁止：`unwrap()`/`expect()` 出现在库代码（测试和 `main` 启动可例外）、`unsafe` 无 `// SAFETY:`、空 `catch`、`todo!()` 进主干。

---

## 7. 测试放哪

| 类型 | 位置 |
|---|---|
| Rust 单元 | 同文件 `#[cfg(test)]`、同模块 `tests.rs`，或 crate 内 `tests/` |
| Rust 集成 | 各 crate 的 `tests/`；跨 crate 场景在 `crates/hbot-parity` / `crates/hbot-redteam` |
| UI 单元 | `apps/web/src/**/*.test.ts(x)` |
| E2E | `scripts/verify-*.ps1` + `scripts/build-desktop.mjs`（当前没有根 `tests/e2e/`） |
| 性能 | `hbot-bench` + `scripts/mem-probe.ps1` / `scripts/startup-probe.ps1` |
| parity | `crates/hbot-parity/tests/` |

规则：bug 先写失败测试；不长期 `skip`；测试不依赖真实平台账号；时间/随机数注入。

---

## 8. 我要改 X，去哪里

| 需求 | 改哪里 | 不要动 |
|---|---|---|
| 新增平台（如飞书） | `hbot-adapters/src/platforms/<name>/` + `hbot-rpc/src/app/runtime/<name>.rs` + `runtime::PLATFORMS` / `PlatformRouter` 注册 | supervisor、队列 |
| 新增 Agent 工具 | `hbot-agent/src/tools/` + 注册表 + 审批分类 + 测试 | 循环骨架 |
| 新增宿主 API | `hbot-code/src/runtime/host_api.rs` + 对应的 `*_api.rs` + `dts.rs` + 权限校验 | UI |
| 新增 DB 表 | 新迁移 + `repositories/` + `db/ops.rs` + `db/api/<domain>.rs` + 需要时加 DTO | 旧迁移 |
| 新增 UI 页面 | `features/<name>/` + 路由 + 命令 | 其他 feature 内部 |
| 新增 Bot 模板 | `crates/hbot-code/templates/<id>/` + `manifest.rs` 的 `TEMPLATE_IDS`/能力声明 + `apps/web/src/features/studio/studio-catalog.ts` + 模板测试 | 把模板源码塞回 `manifest.rs` |
| 新增 IDE 命令 | `hbot-contract/src/dto/command.rs` 加 Command + `hbot-rpc/src/dispatch.rs` + `hbot-rpc/src/app/handlers/<domain>.rs` + `apps/web/src/lib/ipc.ts`（入参/出参类型）+ `apps/web/src/lib/command-registry.ts`（wire / data-void-custom / 可选字段）+ `apps/web/src/lib/ipc-mock.ts` 的 `MOCK_HANDLERS`；只有 `custom` 命令才动 `ipc-tauri.ts` + 快捷键表 | 在各组件里自己写 IPC；给同形命令再手写一个 tauri case |
| 新增编辑器能力 | `features/editor/` + `lib/monaco/`；文件操作走 `hbot-workspace` | 直接调 `fs`/`invoke` |
| 新增调试能力 | `hbot-code/src/runtime/debug_host.rs` + `hbot-code/src/instrument.rs` + `hbot-rpc/src/app/debug/` + 事件 + `features/debug/` | 改动 release 构建 |
| 新增平台模板 | `hbot-adapters/src/platforms/<name>/` + 能力矩阵 + 模板夹具 | 在 Agent 提示里硬编码平台分支 |
| 改 Agent 上下文 | `hbot-agent/src/prompt.rs` + `loop.rs` + `gateway.rs` + 评测集 | 在 UI 里拼上下文 |
| 改协议 | `hbot-contract/src/dto/` → `cargo xtask gen` → UI 修编译错误 | 手写 DTO |
| 换 LLM 供应商 | `hbot-agent/src/provider/` + 预设 + 测试 | 工具层 |
| 改沙箱限制 | `hbot-code/src/limits.rs` + `hbot-code/src/runtime/isolate/mod.rs` + `runtime/isolate/event.rs` + 预算文档 | 宿主 API 白名单 |
| 加命令 | `tools/shell.rs` + 审批 + OS 隔离测试 | 另起执行通道 |

---

## 9. 生成物与忽略

```text
target/                 Rust 构建
node_modules/           UI 依赖
dist/                   UI 构建
apps/web/src/generated/ 生成但入库（便于 review 与离线构建）
examples/*/hbot.d.ts     生成但入库（每个示例一份，`cargo xtask gen` 刷新）
.hbot/                  运行数据（每项目）
*.db *.db-wal *.db-shm
```

- `.hbot/` 永不入库；项目源码（`bot.ts`/`hbot.json`）入库由用户决定。
- 生成文件头必须写 `// @generated by xtask; do not edit`。

---

## 10. Agent 工作流（进入仓库先读这 8 步）

1. 读 `AGENTS.md` 与本文；确认改动落在哪个 crate/feature。
2. `git status`；不动无关文件。
3. 找到现有同类实现，优先复用；不新增“第二套”。
4. 先写/改测试（失败），再实现。
5. 跑最小闸门：`cargo fmt`、`cargo clippy -p <crate>`、`cargo test -p <crate>`；UI 改动跑 `npm --prefix apps/web run check`（有 pnpm 时等价于 `pnpm --dir apps/web run check`）。
6. 涉及契约：`cargo xtask gen`，把生成物一起提交。
7. 提交前跑 `./scripts/check.sh`（或 `just check`）。
8. 更新受影响的文档与 ADR；不留“以后补”。

禁令：不引入 Node 运行时、不建节点/流程引擎、不手写第二份契约、不静默吞错、不把密钥写日志、不改 `generated/`。

---

## 11. 提交与格式

- Conventional Commits：`feat(agent): ...`、`fix(bot): ...`、`docs(adr): ...`。
- Rust：`cargo fmt`；TS：Biome（单引号、无分号、宽 100）。
- 一次提交一件事；生成物与源码同提交。
- 不提交 `target/`、`node_modules/`、`.hbot/`、数据库文件。

---

## 12. 旧目录 → 新目录（迁移参考）

| 旧 | 新 |
|---|---|
| `src/main/services/bot/` | `crates/hbot-bot/` + `hbot-adapters/platforms/` |
| `src/main/runtime/FlowInterpreter.ts` | 删除；由 `hbot-code` + 生成代码替代 |
| `src/main/services/agent-core/` + `agent-engine/` | `crates/hbot-agent/`（只保留一个循环） |
| `src/main/services/ai/tools/` | `crates/hbot-agent/src/tools/` |
| `src/main/services/ai/tools/registry.ts`（1620 行） | 拆到各工具文件 + 一个注册表 |
| `src/main/services/infra/`（SQLite/文件） | `crates/hbot-store/` + `hbot-workspace/` |
| `src/preload/index.ts` + `src/renderer/src/types/ipc.ts` | `hbot-contract/src/dto/` + 生成 TS |
| `src/renderer/src/components/blocks/`（节点） | 删除 |
| `src/renderer/src/stores/flow/`（19 个 slice） | 删除；编辑器只编辑文件 |
| `src/main/vendor/dsh/` | 按需重写为 Rust（jobs/goal/lsp 不直接搬） |

---

## 13. 目录变更

- 新增顶层目录、新增 crate、改变依赖方向：必须写 ADR 或在现有 ADR 追加“变更记录”。
- 目录不是审美问题：**它决定 Agent 的默认落点**。路径含混，Agent 就会把代码写到错的地方。
- 每个 crate/feature 目录建议有 5–15 行的 `README.md`：放什么、不放什么、一个例子。没有也行，但 `AGENTS.md` 必须能指路。

