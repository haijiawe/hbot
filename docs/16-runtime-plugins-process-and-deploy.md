# 16 运行时插件、进程模式与远端部署（2026-11-27）

> 本文是 #109 的实现说明与边界记录。三件事都落地了，但都不是参考项目 BotDeck
> 的原样移植；每节先写“做了什么”，再写“没做什么、为什么”，避免把边界读成承诺。

## 1. 运行时插件：声明式工具包，Node 是可选兼容层

参考项目 `BotDeck/runtime/plugins` 用 Node `worker_threads` 加载 `.mjs` bundle，
提供 `registerTool` / `onMessage` / `fetch` / 知识检索。本仓库不把 Node 放进宿主，
但允许插件在**显式声明**后使用用户环境里的外部 Node。

v1 的选择是：插件只声明清单与工具传输；`command` / `http` 不需要 Node；只有
`node` 传输才由 `CommandRunner` 启动外部 `node`。因此默认路径仍是“宿主零 Node 依赖”。

- 目录：`.hbot/plugins/<id>/plugin.json`（已安装）、`.hbot/plugin-catalog/<id>/plugin.json`（可安装）。
- 清单：`schemaVersion: "hbot.plugin/v1"`、`id`（小写字母开头 2–40 位）、`name`、`version=x.y.z`、
  `enabled`（默认 true）、`permissions`（仅 `command` / `network`）、`tools`（1–32）。
- 工具：`id` / `label` / `description` / `risk`（read|write|command|network|external）/
  `timeoutMs`（1000–30000）/ `inputSchema` / `transport`。
- 传输：
  - `command`：`program` + 固定 `args`，Agent 的 JSON 参数作为最后一个 argv；必须声明
    `command` 权限，`program` 还必须在项目 `.hbot/agent.json` 的 `allowedPrograms` 里。
  - `http`：`url` + 固定 `headers`，POST JSON；必须声明 `network` 权限；URL 必须 HTTPS，
    只有回环地址允许 HTTP；不跟随重定向。
  - `node`：`entry` 指向插件目录内的 `.mjs` / `.js` / `.cjs`，必须声明 `command` 权限，
    且项目 `.hbot/agent.json` 的 `pluginNode`（例如 `"node"`）或 `HBOT_PLUGIN_NODE` 已设置。
    宿主用一次性适配器启动 `node`，把 JSON 参数放进环境变量，收集 stdout/stderr；入口缺失、
    符号链接、路径逃逸、超过 2 MiB 都拒绝。`pluginNode` 与 `allowedPrograms` 是两条独立授权：
    放行 Node 插件不会让 `run_command` 能直接跑 `node -e`。入口必须导出 `activate(ctx)`
    （BotDeck 风格）或 `run(args, ctx)`。
- 上限：清单 64 KiB；插件目录 8 MiB / 200 文件 / 深度 8；单次输出 64 KiB；参数 64 KiB。
- 工具名 `plugin__<plugin>__<tool>`，非法字符换 `_`；与内置工具进同一张 `ToolRegistry`，
  因而同样走参数 → 沙箱 → 审批 → 审计。命令 / Node 插件最低沙箱 `Danger`，HTTP 插件
  `WorkspaceWrite`。
- 安装只拷贝常规文件、不跟随符号链接；目标已存在拒绝，失败清理半成品；`set_enabled` 只改
  `enabled` 并保留未知字段；`plugin.json` 是符号链接时拒绝读取。
- UI：Bot 详情“插件”页签读项目级安装目录、启停、卸载、显式试跑。试跑是用户本地动作，
  不走 Agent 审批；命令 / Node 插件按 danger 执行，命令插件仍受 `allowedPrograms`
  约束，Node 插件受独立的 `pluginNode` 约束。

**边界**：插件是项目级的，不是每 Bot 独立安装；没有 `onMessage` 钩子、没有插件自带 UI、
没有签名/完整性校验、没有插件市场下载。`.hbot/plugins` 只扩展 Agent 的工具面，不接管 bot
的消息生命周期；用户行为与后续「功能包」走项目 TypeScript（见 `docs/10` §5.1），不从这里加载。
Node 传输是**可选兼容层**，不是性能路径：每次调用
启动一个 Node 进程，适合需要 Node 生态的少量工具；高频工具应使用 `command`（Rust/原生）
或后续的 WASM 传输。Node 子进程不是 QuickJS 沙箱，能读写文件、访问网络、起子进程。


## 2. 进程模式：一项目一 runtime 进程，`bot` 模式要求单 Bot

执行面仍是 A 路线（[`docs/14-per-bot-process.md`](14-per-bot-process.md)）：一个项目文件夹 =
一个 `<project>/.hbot/hbot.db` + 一个 `hbot serve --project` runtime 进程；桌面壳只做
`ProjectSupervisor`、UI 与汇总。

在此基础上新增 `bots.json` 根的 `processMode`：

- `project`（默认）：一个项目进程可承载多个 Bot；同进程内每个 Bot 用独立 isolate。
- `bot`：项目**只允许一个 Bot**；该 runtime 进程就是这个 Bot 的独占 OS 进程。
  - `bot_process_mode_set` 切到 `bot` 时，Bot 数必须恰好 1，否则 `-32002`；
  - `bot` 模式下 `bot_create` 拒绝添加第二个 Bot；
  - 切模式前必须停止所有 Bot（不做在线迁移）；
  - `BotProcessView` 明确回 `mode` / `runtimeScope` / `botCount` / `hostPid` / `note`。
- `bot_process_model` 是只读视图；`hostPid` 只在有 Bot 运行时给当前 runtime 进程 PID，
  否则为 `null`，不伪造。
- UI：Bot 实例页新增“进程模式”卡，显示模式、承载范围、Bot 数、PID，并提供启停切换。

**边界**：多 Bot 项目仍然共用一个 OS 进程；没有实现“多 Bot 项目里每个 Bot 一个 PID”。
要在多 Bot 项目拆进程，需要拆分项目库、WS 端口与 supervisor，当前没有方案，也不假装。

## 3. 远端部署：`hbot.deploy/v1` JSON，token 只从环境变量读

本地发布版本库（`release_publish` / `list` / `rollback`）不变；新增
`release_deploy { version, target }`：

- 从 `<data_dir>/releases/<project-key>/<version>/files` 读制品，**上传前重算
  `artifact_hash` 与文件数**，与 `release.json` 不一致就拒绝；总字节上限 32 MiB。
- Body：`{ schemaVersion: "hbot.deploy/v1", projectName, version, artifactHash,
  manifestHash, botsHash, files: [{ path, sha256, contentBase64 }] }`。
- 目标：只允许 `https`；只有回环地址（localhost / 127.0.0.1 / ::1）允许 `http`；
  拒绝 URL 里的用户名/密码、query、fragment；不跟随重定向。
- 认证：`Authorization: Bearer <HBOT_DEPLOY_TOKEN>`；token 只从环境变量读，不落项目文件、
  不回显、不写日志。非回环目标没有 token 直接拒绝。
- 响应：只把 2xx 当成功；4xx/5xx 回状态码与截断后的响应体（token 出现时打码）。
  响应体上限 64 KiB。`DeployResult` 明确只表示“目标端收下”，不代表远端已启动或健康。
- 测试：本地 loopback mock HTTP server 验证真实 POST、`content-length` 与响应状态；
  URL 规则、凭据/query 拒绝、body base64/相对路径各有单测。
- UI：发布面新增部署目标输入与每个版本的“部署”按钮；结果显示 HTTP 状态、文件数、字节数、
  耗时与制品哈希前 12 位。

**边界**：没有目标端 SDK/服务端实现；没有断点续传、重试队列、灰度、签名、回滚确认；
没有把 `bots.json` 放进部署包（与本地发布一致，避免凭据副本）。目标端必须自己实现
`hbot.deploy/v1` 的接收与落盘。

## 4. 后续补齐：每 Bot 人设进入提示词与“对话”页签

这一节不属于 #109 的三项，但它补上了 M1 留下的“persona 不驱动提示词”和“缺 chat 页签”。

- **运行时**：`BotScopedAiSource` 包住 `HostAiSource`，每次起 isolate 时读该 Bot 的
  `profile.persona` / `systemPrompt`，拼成 `ctx.ai.complete` 的 system 前缀；每 Bot 人设优先，
  旧项目回落到 `hbot.json` 的项目级 `persona`。调用方自己写的 `system` 追加在人设之后，
  不会被覆盖。它只改提示词，不授予工具或沙箱能力。
- **对话**：新命令 `bot_chat { botId, messages }`，按 profile 的模型覆盖 / 温度调宿主
  provider。最多 50 条、合计 32k 字符，只允许 `user` / `assistant`；不带工具、不写项目
  文件、不落会话库。UI 在 Bot 详情新增“对话”页签，历史只在该页签内持有，刷新即清空。
- **边界**：聊天不是平台消息链路，不会进入 `inbound`/`outbound`；模型仍是宿主级配置，每 Bot
  只覆盖模型名与温度，不提供每 Bot 的 baseUrl / key。Bot 运行时是否真的用 `ctx.ai` 仍由
  项目代码决定；人设进入的是“调用 `ctx.ai` 时”的 system，不是自动回复引擎。

