# BotDeck Rust-first 迁移状态

**结论**：BotDeck 现在是单一的 **Rust 宿主 + React/TS 前端**。`projects/` 是唯一项目源；项目库、进程启停、QuickJS 启停、Agent、模板生成全部由 Rust 提供。旧 Node 运行层（8787/8788）和旧 Node-only 页面已从仓库删除。

这份文档只写“现在什么是真的、什么是假的、还剩什么”，不重复架构设计。

## 1. 已落地的真实链路

### 项目库

- 扫描 `projects/<id>/hbot.json`，返回 `ProjectEntry`（运行时、语言、平台、Bot 数、PID、命令、日志路径）。
- 进程型项目：Rust 读 `runtime.command` / `cwd` / `env`，直接 `tokio::process` 拉起；Windows 加 `CREATE_NO_WINDOW`，stop 用 `taskkill /PID <pid> /T /F`；日志写 `<projects>/.hbot/run/<id>.log`。
- QuickJS 项目：项目库命令在 Rust 进程里走核心 `project_open` + `bot_start`；`bot_stop` 走同一条核心命令。在线状态由 `ProjectLibrary` 登记，不用假 PID。
  - `bots.json` 必须有至少一个 `bots[0].id`；缺配置时启动返回可读错误，不猜平台。
  - 新建 QuickJS 项目会生成 `bots.json`（默认读取 `hbot.json` 的 `platform.kind` / `platform.ws`），让项目有完整的启动配置。
- 桌面命令：`botdeck_projects` / `botdeck_project_create` / `botdeck_project_start` / `botdeck_project_stop` / `botdeck_project_log`。
- 新建项目：
  - QuickJS：调用 `hbot_code::manifest::scaffold`，生成 `hbot.json`、`src/main.ts`、`hbot.d.ts`、`AGENTS.md`、`tsconfig.json`、`.gitignore`、`bots.json`；
  - 进程型：生成 `hbot.json` 与 Python / Node / Go 心跳骨架；平台连接由 Bot 自己实现，不假装已接上。
- 前端 `apps/web/src/pages/Projects.tsx`：搜索、3 秒重扫、启动/停止、2 秒日志尾巴、新建项目弹窗；QuickJS 卡片同样有启动/停止按钮。

### Bots 运行面

- 后端直接复用现有 `bot_list` / `bot_start` / `bot_stop` / `bot_inject` / `bot_conversations` / `bot_jobs` / `bot_waits` / `logs_tail`，没有新增 Node 服务或第二套运行态。
- 前端 `apps/web/src/botsApi.ts` 统一走 `dispatch`；`pages/Bots.tsx` 提供项目选择、Bot 卡片（`bots.json` 声明 + 库内状态）、启停、会话/作业/等待/日志。
- 项目上下文由 `projectContext.ts` 记录：同一项目只 `bot_list`，切换项目才 `project_open`；切换提示会停掉旧项目 Bot、清 Agent 回合与待审 Diff。
- `bot_list` 会补进 `bots.json` 声明但库里没有行的 Bot（`updatedAt=0`、`stopped`）；这类 Bot 不请求会话/作业/等待详情，避免把 `not found` 当红屏错误。

### 设置（只读）

- 后端新增 `settings_get`：读 `<dataDir>/agent.json` 与 `HBOT_LLM_*` / `HBOT_SANDBOX` / `HBOT_COMMAND_ALLOW` 等环境变量，返回 `SettingsStatus`；命令成功不要求配置完整，诊断放在 `modelError` / `sandboxError`。
- **密钥只报告存在性**：`apiKeySet` 是布尔值，DTO、日志、UI 都不含明文；`envOverrides` 只列非空的变量名，不列值。
- 前端 `apps/web/src/settingsApi.ts` 做运行时形状校验；`pages/Settings.tsx` 展示 provider/baseUrl/model/maxSteps、API Key 状态、沙箱档位与命令白名单、`agent.json` 路径与文件存在性。
- 设置页**只读**：不写 `agent.json`、不提供“保存”假按钮；用户修改文件/环境变量后点“重新读取”。旧 Node 设置页没有恢复。
- 浏览器预览无 IPC 时只显示“设置来自 Rust 桌面端”，不回退 mock。

### Agent

- 后端是 `crates/hbot-rpc` 里的 Rust Agent：`project_open` → `agent_send` → 模型流式输出 → 工具网关 → 审批 → Diff 提案 → `edit_apply` / `edit_reject`。
- 桌面端用 `AgentEventQueue` 缓冲 `agent.delta` / `agent.step` / `agent.done` / `agent.tool` / `approval.request` / `agent.diff`，前端 220ms 轮询 `botdeck_agent_events`。
- `agent.done` 是显式回合结束；前端不再用“多久没事件”猜结束。成功、失败、取消都会发。
- 写入不直接落盘：`write_file` / `edit_file` 生成待审编辑，UI 显示 Diff；`edit_apply` 才写，写前比对基线哈希（冲突返回 `-32003`）。
- 前端 `NativeAgentPanel`：选项目、打开项目、聊天、工具状态、审批、Diff 接受/拒绝、停止；接受/拒绝后有明确结果提示。
- `list_dir` 的空串 / `./` 统一当作工作区根目录，不再把“列根目录”变成工具错误。

### 前端

- `App.tsx` 挂载 `Sidebar`、`Header`、`Projects` / `Bots` / `Settings` 页面、`NativeAgentPanel`、`CommandPalette`；没有旧 Studio / 巡检 / 平台 / 能力页面。
- `main.tsx` 只加载 `tokens.css` / `base.css` / `app.css`；旧 `runtime.css` / `studio.css` / `surfaces.css` / `inspection.css` 已删除。
- 浏览器预览没有 Tauri IPC 时，项目库、Bots、设置都只显示“只在 Rust 桌面端可用”，不回退 mock，也不显示假按钮。

### 旧 Node 运行层

- `botdeck-runtime/`（`start.mjs`、`runtime/supervisor.mjs`、`server/studio-api.mjs`）已从仓库删除。
- 旧前端 `studioApi.ts` / `settingsApi.ts` / `adaptersApi.ts` / `inspectionApi.ts` / `store.ts` 已删除；`package.json` 的 `backend` 脚本已删除。
- 旧 Node 数据副本（Agent 状态、Studio 项目、bots、平台能力目录）已移到本机
  `%APPDATA%\hbot\legacy-botdeck-data-2026-11-24`，**不进入仓库**，只用于将来需要时人工迁移。

## 2. 仍未实现的部分

旧 Node 页面删除后，以下能力**当前产品里没有**，不要声称已经完成：

- Studio 的 LLM 生成、项目账本、surface / 发布 / 评测；
- 巡检告警、恢复任务、通知；
- 旧 Bot 实例的编辑（人设 / 模型 / 知识 / 工具 / 权限）、平台接入、能力中心、插件市场、集群设置；
- Native Agent 的历史持久化与按 session 过滤事件；目前仍是“当前面板会话”的体验。

这些功能要做，必须先在 Rust 侧建命令、数据模型和测试，再在 React/TS 里加入口；不允许重新拉 Node HTTP 回来填坑。

## 3. 验证口径

- 项目库新建/启动/日志：桌面端实机跑通过进程型 Python 项目；QuickJS 也已在真实桌面端跑通“创建 → 启动 → 在线 → 停止 → 离线 → 删除测试项目”。
- Bots 页面：桌面端实机跑通“打开 Bots → 加载项目 → 列出声明 Bot → 启动失败原样报错 → 切换项目提示并重载”；会话/作业/等待为空态与未落库 Bot 的“先启动”提示已验证。
- 设置页：桌面端实机读真实 `agent.json`，显示“模型已配置 / API Key 已配置 / 沙箱工作区写入 / 白名单 0 项 / 配置文件存在”；页面文本不含密钥值；`settings_get` 的 DTO 形状与密钥不泄漏有单测。
- Agent 写盘：桌面端实机走完“审批 → agent.diff → 接受全部 → 文件落盘”，拒绝路径不写盘。
- 自动化：`cargo test -p hbot-rpc project_library::tests`；`cargo test -p hbot-rpc agent`；`cargo test -p hbot-rpc app::commands::settings`；`cargo clippy -p hbot-rpc -p hbot-desktop -- -D warnings`；`pnpm --dir apps/web run check`（含 `projectContext.test.ts` / `botsApi.test.ts` / `settingsApi.test.ts`）。
- 六道闸门命令见 `docs/05-quality-gates.md`；本机没有 bash，按脚本里的步骤逐条跑。

## 4. 下一步建议

1. 给 Native Agent 补会话历史持久化与按 `sessionId` 过滤事件。
2. 如果要恢复工坊：先做 Rust 侧的项目模板 / 生成 / 校验命令，再接 React 页面。
3. 如果要恢复巡检：先定义 Rust 的快照数据源（项目状态、日志错误、进程健康），没有真实数据源不显示入口。
