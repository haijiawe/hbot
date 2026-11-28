# ADR-0008 · BotDeck 单壳：启动台 + Bot 工坊 + 代码编辑子工作区

- 状态：**Accepted**（2026-11-26）
- 相关：`docs/12-hub-ui-migration.md`（执行计划与 DoD）、`docs/13-botdeck-gap-audit.md`（缺口审计）、[ADR-0007](0007-no-node-in-the-build.md)（不引 Node 进产品链路）
- 取代：无。本 ADR 修正此前“IDE 取代开发模式”的设想。

---

## 1. 背景

hbot 现有 `apps/web` 是 IDE 形态：活动栏、Bot 工作台、Agent 栏、底部日志/试跑并排。参考项目 BotDeck 已有更清楚的“运行控制台 + Bot 工坊”信息架构，但它自带 Node server、内存 store、demo data 与独立契约，不能原样搬进 hbot。

用户已明确的边界：

- BotDeck 是 hbot 的壳，可以做主界面；
- 保留 BotDeck 的「启动 / 开发」切换与工坊 8 个工作面、模板/角色库；
- IDE 能力不能丢，但只是工坊项目里的代码编辑面；
- 不引入 Node 产品后端、Electron、第二套前端工程、第二套状态层或第二套契约；
- 不做假按钮、假数据、假发布。

因此需要一条 ADR 固定“壳与开发面”的关系，避免后续把「开发」又改回 IDE，或做成两个应用。

---

## 2. 决策

### D1 唯一顶层壳是 `BotDeckShell`

`apps/web/src/main.tsx` 只挂 `BotDeckShell`。视图状态是 `hub | studio | project | code` 四态；顶部只有「启动 / 开发」两个模式，`project` 与 `code` 都归在「开发」下，**没有第三个顶层 IDE 模式**。

没有第二个根组件、第二个活动栏、第二个侧栏、第二个 Agent 栏或第二个状态栏。

### D2 「启动」是运行控制台

启动模式保留 10 页：启动台、Bot 实例、巡检告警、运行日志、平台接入、能力中心、角色库、设置、作业看板、设计文档。数据只来自真实 `dispatch` 命令与事件；没有后端来源的字段显示 `—` 或“未接入”，不补 0、不造曲线。

### D3 「开发」是 Bot 工坊，不是 IDE

开发模式默认进入工坊总览；工坊项目页保留 8 个 surface（蓝图、工作窗口、能力、编排、评测、发布、观测、工程），模板库与角色库继续作为开发模式内的目录页。发布面接本地版本化发布（发布/回滚真实命令，不推送远端，见 ADR-0010），不提供假按钮。

### D4 IDE 降为工坊项目里的代码编辑子工作区

`CodeWorkspace` 只保留编辑器与底部面板（文件树、Monaco、标签、保存、搜索、问题、调试、设备、回放、试跑、Agent Diff、会话恢复）。它的活动栏、独立 Agent、独立状态栏、命令面板与项目对话框全部上提到壳层，只初始化一次。

从代码面返回项目后，工坊项目与原工作面保持原状态；切换「启动 / 开发」不重置当前文件与未保存缓冲区。

### D5 一套技术栈、一套契约、一套状态边界

- Rust + Tauri 2 + React 19/TS + Vite 8 + Zustand 5；
- 所有 IPC 仍走 `lib/ipc.ts` 的 `dispatch`，底层是 `crates/hbot-contract/src/dto` 生成的 51 条命令 / 71 个生成文件；
- 三个主 store 仍是 `workspace` / `agent` / `run`，工坊与代码视图只放本地 UI 状态；
- 视觉令牌集中在 `styles/theme.css` 与 `styles/hub.css`（后者 scope 到 `[data-shell='botdeck']`），组件样式不写死十六进制色值。

### D6 不搬 BotDeck 的运行时

BotDeck 的 Node server、`store.ts`、demo data、HTTP client、`agent-runtime.mjs` 都不进 hbot 产品链路。需要的行为只作为参考，用 hbot 的 Rust 核心、SQLite、Agent 循环与宿主 API 重写。

### D7 没有来源的能力明确标缺

已落地 `AdapterView`、`BotProfileView`、`HostProcessView`、告警持久化、模板脚手架与 `persona` 字段；宿主 PID / CPU / 内存来自 `host_process`，Bot 运行态的 `host_pid` 只是同进程宿主 PID；适配器端点 / 端口 / 连接数 / 最近活动 / 启动握手耗时与协议心跳 RTT 来自 `health()`；单 Bot 内存来自 QuickJS isolate 堆（`isolateMemoryBytes` / `isolateCount`）。网络延迟、单 Bot CPU 与凭据内容仍没有来源，UI 显示 `—`、写“不适用”或“未接入”，不补 0。

工坊项目页的 `StudioProjectView` 是聚合命令：项目名、文件数、清单摘要、Bot 摘要与运行态由 `studio_project` 一次读回；发布面接本地版本命令，见 [ADR-0010](0010-local-release-history.md)。

缺什么、为什么缺，写在 `docs/13-botdeck-gap-audit.md`。

---

## 3. 备选方案与否决理由

| 方案 | 否决理由 |
|---|---|
| 三页精简版（启动 / Bot / 设置） | 丢工坊 8 个面与代码编辑能力，不能满足“原来的开发 UI 一个都不少” |
| 双壳：BotDeck 壳 + 原 IDE 壳 | 两个界面、两套导航与两套 Agent，直接违反“唯一壳” |
| 把「开发」直接换成 IDE | 工坊总览、项目页、模板/角色库消失；用户已明确拒绝 |
| Electron 或 iframe 嵌 BotDeck | 引入第二套运行时与第二套前端；和安全边界、单二进制目标冲突 |
| 搬 BotDeck 的 Node server 与 demo data | 违反 ADR-0007；且 demo data 会把“页面能打开”伪装成“后端已接” |
| 只读参考包 / 静态预览当交付 | 不可运行、不可验收，用户已明确拒绝 |

---

## 4. 后果

### 正面

- 用户只有一个窗口、一套导航：启动看运行，开发做 Bot，代码编辑从项目进入。
- 旧 IDE 能力没有丢，但不再与 BotDeck 争夺“谁是主界面”。
- 契约、状态、视觉与安全边界都只有一份，新增页面不需要第二套基础设施。

### 代价与约束

- 壳层要负责共享组件的唯一挂载点；任何“在代码面再挂一个 Agent/状态栏”的改动都会制造第二套界面。
- 工坊面必须持续接真实数据；一旦某个面退回静态卡片，就会违反 D7。
- `BotDeckShell` 是唯一根，路由与视图切换的测试必须覆盖“切视图不丢状态”。
- 桌面 `minWidth=390`；390×844 的抽屉、Agent 底浮层与表格卡片已在真实 Tauri 小窗走通。

### 验收锚点

- `apps/web/src/app/botdeck-shell.tsx` 是唯一根；
- `docs/12-hub-ui-migration.md` 的 DoD 与 `docs/13-botdeck-gap-audit.md` 的 **32 / 0 / 0** 计数（390×844 响应式已在真实 Tauri 小窗验收；P1-06 与 P5-02/P5-04 已真机验收）；
- `cargo run -p xtask -- gen --check` 通过（71 个生成文件）；
- web `tsc --noEmit`、IPC no-any、`vitest run`（77 文件 / 913 用例）与 `vite build` 通过。

---

## 5. 未决

以下不改变本 ADR 的壳决策：

1. 启动自动重开上次项目已改为默认开启（`autoReopenLastProject` 缺失/坏值回落 `true`，显式 `false` 仍关）；
2. 网络延迟与单 Bot CPU 仍没有核心来源，是否另做探针/采样；
3. 适配器实时心跳 RTT 已用 `health()` 的 `heartbeat_rtt_ms` 读模型落地；OneBot 主动 WS ping/pong，QQ op:1/op:11 ACK，local 不适用。

已定：模板建真实脚手架（11 个模板）、角色写 `hbot.json` 的 `persona` 字段、`AdapterView` 走适配器 `health()`；发布走本地版本化（ADR-0010），远端不做；评测/编排/蓝图继续复用现有回放、`bot_jobs`/`bot_waits` 与清单，不另开域。
