# BotDeck ↔ hbot 功能对齐审计（2026-11-27）

这份文件回答一个和 `docs/12` / `docs/13` 不同的问题：

- `docs/12` 记的是 **32 个迁移任务**有没有闭环；
- `docs/13` 记的是**页面/读模型**接没接真实数据；
- 这里记的是**参考项目 BotDeck 的功能面**与 hbot 的差距，以及用户已拍板的对齐路线。

**结论先说：32/32 是任务口径，不是功能 1:1。** hbot 在代码编辑、审批、Diff、密钥与会话加密上比参考更深；
参考在配置化 Bot、平台目录、知识/评测、插件、每 Bot 进程与部署上更完整。下列缺口按“必须补 / 可以后补 / 明确不照抄”分类。

参考源码：`E:\GitHub\我的项目\BotDeck-master`（React 19 + Vite + Zustand；Node `server/`、`runtime/`、`packages/`）。
只读对照，不在本仓库引入 Node 运行时。

---

## 1. 结构性差异

| 维度 | BotDeck | hbot 现状 | 结论 |
|---|---|---|---|
| Bot 是什么 | **配置化 profile**：每 Bot 一套 persona / systemPrompt / 模型 / 知识 / 工具 / 权限 / 接入 | **代码 Bot**：`src/main.ts` 的 handler 驱动；`persona` 只是项目级展示元数据 | 用户已拍板转**配置化 Bot**，见 §4 M1 |
| 执行面 | 一个 Node `studio-api` + 每 Bot 子进程 `bot-worker.mjs` | 一个项目一个 `hbot serve` runtime，多 Bot 共享 isolate 宿主 | 用户已拍板**每 Bot 独立进程**，见 §4 M4 |
| 插件 | 运行时 catalog / Ed25519 / worker / config / upgrade | 编译期端口 + crate；`docs/10:80` 明确不做运行时插件 | 用户已拍板**运行时插件**，见 §4 M4；需要新 ADR 取代 `docs/10` 的结论 |
| 发布 | env / promote / channel / `.botpkg` / 单端口 host | 本地版本库 `release_publish/list/rollback`，ADR-0010 明确不做远端 | 用户已拍板**远端部署**，见 §4 M4；需要新 ADR 取代 ADR-0010 的边界 |
| 测试/证据 | 部分接口是演示桩 | 不造假：无数据源就不画 | 参考的桩**不能照抄**，见 §3 |

---

## 2. 前端缺口（按页面）

| 页面/面 | BotDeck 有 | hbot 现状 | 优先级 |
|---|---|---|---|
| 启动台概览 | 四 KPI + 消息曲线 + 平台分布 | 四 KPI（在线/接入/状态/文件）+ Bot 卡 + 宿主指标；**没有消息曲线/平台分布** | P2（平台分布可由 `bot.platform` 真算；消息曲线无计数来源，不造假） |
| Bot 实例 | 新建/删除/搜索/账号/端口/分组/自启 | 状态筛选 + 启停；无新建/删除/搜索 | **P0**（M1 的 CRUD 一起做） |
| Bot 详情 | 5 页签 `run/config/chat/plugins/logs` | `overview/config/chat/plugins/capabilities/board/conversations/logs`；config/chat/plugins 均已接真实后端，多出的 capabilities/board/conversations 是 hbot 自有真实面 | 已对齐（2026-11-27） |
| Bot 资料 | 每 Bot persona/systemPrompt/模型/知识/工具/权限/接入 | 每 Bot profile 7 字段可编辑；`persona`/`systemPrompt` 已进入 `ctx.ai` 提示词；模型只覆盖模型名/温度，接入仍是 `bots.json` | P0 剩余：每 Bot 独立 baseUrl/key 未做 |
| 角色库 | 选角色 → 生成/套用到 Bot | 已能从启动侧进入 `StudioRoleLibrary`；仍写项目级 `persona` | P0 收口（M1 改 per-Bot） |
| 能力中心 | Agent 工具目录 + 平台能力库 + 插件目录 | 只显示 `hbot.json` 的声明/授权/装配 | P1（M3） |
| 平台接入 | 9 平台目录 + adapter action/control/events | 3 个生产适配器 + 健康读模型 | P1（M3，先补目录与缺口提示，不伪造 9 个实现） |
| 工坊项目 | brief/success/version/channels/limits/policy/surface 可编辑 | `StudioProjectView` 只有 root/name/fileCount/manifest/bots；8 面多为只读派生 | **P0**（M2） |
| 工作窗口 | plan/artifacts/checks/run ledger | 健康检查 + Bot 登记 + 文件数 | P1（M3） |
| 巡检 | 阈值/实例覆盖/通知/投递记录/自动恢复 | KPI + 日志计数 + 确认/静默 + 手动重启 | P1（M3，自动恢复需状态机，不能只改 status） |
| Agent 面板 | plan 步骤/usage/cost/review/next/ledger/restore | 流式/工具卡/审批/Diff/取消/会话恢复；无 usage/cost/ledger/restore | P1（M3） |
| 全局日志 | 全部实例 + Bot 筛选 + 下载 | 当前选中 Bot + 清空 | P2 |
| 会话分页 | 参考本身是内存列表 | 后端 `agent_sessions_page/prune` 已有；UI 已接“更多”游标；prune UI 未接 | P2（prune 入口） |

### 2.1 本轮已修的“承诺内缺口”

- 启动侧角色库不再是 `HubUnavailable`，改为真实 `StudioRoleLibrary`。
- `ipc.ts` / `ipc-tauri.ts` / `ipc-mock.ts` 接上 `agent_sessions_page` 与 `agent_sessions_prune`；
  `agentStore` 增加 `sessionsHasMore` / `sessionsLoadingMore` / `loadMoreSessions()`；
  历史下拉出现“更多”，按 `updatedAt + sessionId` 游标追加并去重。
- 文档口径：`docs/13` 的 79/942 与 `docs/12` 的“完整迁移已收口”不再混用任务口径和功能口径。

---

## 3. 参考项目里不能照抄的演示桩

这些接口有路由、有返回，但语义是假的。hbot 要做就补真实数据模型，不能复制响应形状：

| 接口 | 参考实现 | 问题 |
|---|---|---|
| `/evaluation/run` | 按 index 造 pass/fail（`studio-api.mjs:353-358`） | 没有真实评测执行与判据 |
| `/knowledge/.../test` | 返回固定片段（`:252-256`） | 没有检索/命中/引用 |
| `/sessions/.../replay` | clone 会话（`:465-470`） | 不是按输入重跑 |
| `/releases/.../promote` | 只改 status（`:422-434`） | 没有渠道、制品、校验与回滚 |

hbot 的原则不变：**没有数据源就不画、没有执行就不声称跑过**。D10/D11 的判据仍适用于新功能。

---

## 4. 用户已拍板的对齐路线

用户选择：**按参考项目全量对齐**、**Bot 运行时转配置化 Bot**、
**运行时插件 / 每 Bot 独立进程 / 远端部署三项全部实现**。
这覆盖了此前的“不搬 Node 后端”“不做运行时插件”“一个项目一个 runtime”“只做本地发布”等边界；
需要新的 ADR/迁移文档明确 supersede，不能代码里偷偷改。

### M1（任务 #107）配置化 Bot 数据模型与 CRUD

- 每 Bot profile：`persona`、`systemPrompt`、模型、知识、工具、权限、平台接入。
- `bot_create/update/delete` 命令；`bots.json` 从只读升级为可写（原子写 + 冲突检测）。
- persona 真正进入 Agent/Bot 提示词（先复用 `crates/hbot-agent` 单循环，不新写第二套循环）。
- 旧项目级 persona 迁移：保留兼容读取，首次写 per-Bot profile 时回填。
- 前端：Bot 实例新建/删除/搜索；Bot 详情 `config/chat/plugins`；角色库套用到指定 Bot。
- **进度（2026-11-27）**：数据模型 + `bot_create/update/delete/profile_set` + `bots.json` 原子写/冲突检测 + `bot_profile` 读模型 + Bot 实例新建/删除/搜索 + 详情 `config` 编辑 + 角色库写 per-Bot profile 已落地；`bot_chat` 与详情「对话」页签已接真实模型（历史只由 UI 持有，不落会话库）；每 Bot `persona` / `systemPrompt` 已通过 `BotScopedAiSource` 进入 `ctx.ai` 的 system 段（每 Bot 优先，旧项目回落项目级 `persona`）。`bot_chat` 与 `ctx.ai` 都只读 profile，不授予工具或沙箱能力。

### M2（任务 #108）工坊项目 surface 持久化

- `StudioProjectView` 扩到 brief/success/version/channels/limits/policy/surface。
- `studio_surface_set` 持久化；8 个 surface 从“只读派生”变“可编辑状态”。
- 迁移：旧项目从 manifest/文件推导一次，之后以持久化状态为准。
- **进度（2026-11-27）**：`surface` 已持久化到 `.hbot/studio.json`（`studio_surface_set`，未知值 -32002、`baseHash` 冲突 -32003、未知字段保留、损坏文件回落 `workbench` 并带 `studioError`）；项目页切换工作面即写回，打开项目时恢复上次工作面。brief/success/version/channels/limits/policy 仍是只读派生。

### M3（任务 #106）平台、知识、评测与 Agent 账本

- 平台：9 平台**能力目录** + 未实现适配器明确标“目录可见、运行时不可用”，不伪造连接。
- 知识：真实知识源、索引、检索、引用与测试；先做本地文件/URL 源，不引入 Node。
- 评测：真实用例、执行、判据、报告；禁止按 index 造 pass/fail。
- Agent 账本：run ledger、usage/cost、restore；审批/审计仍按完整动作。
- 巡检：阈值、实例覆盖、通知、投递记录、自动恢复状态机。
- **进度（2026-11-27）**：平台 9 条目录（3 `native` / 6 `catalog`，目录可见但建 Bot 仍被配置校验拒绝）、知识检索（只读 profile 登记的项目内文本，关键词打分 + CJK bigram，路径越界/不可读进 `sources.error`）、知识评测（`.hbot/eval/cases.json` 逐条真查、按 `expect` 片段判定）、Agent 运行账本（`source='agent'` 日志按会话短前缀聚合工具成功/失败、轮失败/取消与 token）已落地；巡检自动恢复与 usage/cost 仍按下面的边界未做（成本没有价目表，账本只给 token）。

### M4（任务 #109）运行时插件、每 Bot 进程、远端部署

- 插件技术栈未定：Rust crate / WASM / JS worker。宿主不依赖 Node；插件可显式使用外部 Node，见 ADR-0011。
- 每 Bot 独立进程：与现有“一项目一 runtime + 多 isolate”迁移路径未定；队列/outbox/adapter 池是否拆到 Bot 级要先定。
- 远端部署：协议、认证、制品格式、签名、systemd/单端口 host；与 ADR-0010 本地发布并存或取代，先写 ADR。
- 运行时插件：catalog、签名（参考用 Ed25519）、worker、配置、升级；撤销与审计按 `docs/09` 的闸。
- **进度（2026-11-27）**：v1 已落地，按“声明式插件 + 可选外部 Node”实现——
  清单/工具/权限/上限与 `plugin_*` 六条命令、Bot 详情“插件”页签、`command` / `http` /
  `node` 传输与 Agent 工具表动态注册均已有；`.mjs` 插件在显式 `node` 传输且项目
  `.hbot/agent.json` 的 `pluginNode` 已设置时可执行，宿主不链接 Node；`pluginNode`
  与命令白名单分开，`run_command` 仍不能直接跑 `node -e`。每 Bot 进程落成 `bots.json` 的
  `processMode`（`project` / `bot`，`bot` 模式要求项目恰好一个 Bot，切模式先停机），
  仍是“一项目一 runtime 进程”，多 Bot 项目没有每 Bot 一个 PID。远端部署落成
  `release_deploy` + `hbot.deploy/v1`（HTTPS/回环、Bearer `HBOT_DEPLOY_TOKEN`、禁重定向、
  上传前重算制品哈希），没有目标端服务/签名/灰度/断点续传。详见
  [`docs/16`](16-runtime-plugins-process-and-deploy.md)。

---

## 5. 验收判据（每个里程碑都按这四条）

1. **真实数据**：没有数据源就返回空/不可用，不造数；演示桩不算完成。
2. **可回退**：写操作原子写、冲突显式报错；迁移有旧格式读取与回填测试。
3. **闸门**：`cargo test --workspace --tests`、`fmt`、`clippy`、`gen --check`、`deps`、`pnpm -C apps/web check` 全绿。
4. **真机**：至少一条真实 Tauri 路径 + 一条失败/拒绝路径；截图或命令输出入库到 HANDOFF。

---

## 6. 与旧文档的冲突

| 旧结论 | 位置 | 状态 |
|---|---|---|
| 不搬 `server/`、`runtime/`、`packages/cli/` | `docs/12:311` | 被用户“全量对齐”覆盖；仍不搬 Node 运行时，只对齐功能 |
| 不搬 planner/operator/critic 三角色 | `docs/12:249` | 不复刻三角色循环；配置化 Bot 复用单一 Agent 循环 |
| 不做运行时动态插件 | `docs/10:80` | 被用户拍板覆盖；技术栈待 ADR |
| 一个项目一个 runtime 进程 | `docs/14:5` | 被用户拍板覆盖；每 Bot 进程迁移路径待 ADR |
| 本地版本化发布，不做远端 | ADR-0010 | 被用户拍板覆盖；远端协议待 ADR |

在这些新 ADR 落地前，代码仍按现状运行；文档不再声称“已完整对齐”。
