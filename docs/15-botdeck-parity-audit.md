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
| 启动台概览 | 四 KPI + 消息曲线 + 平台分布 | 四 KPI + Bot 卡 + 宿主指标 + 24 小时消息曲线（真实 inbound/outbound 分桶）+ 平台分布（按 `bot.platform` 真算） | 已对齐（批次 3A）；曲线只画有消息的桶，不补 0 |
| Bot 实例 | 新建/删除/搜索/账号/端口/分组/自启 | 搜索/新建/删除已接真实命令；账号/端口/分组 + 随项目自动启动已接 `bots.json` | 已对齐（批次 3B）；端口只做登记，不改变当前适配器连接方式 |
| Bot 详情 | 5 页签 `run/config/chat/plugins/logs` | `overview/config/chat/plugins/capabilities/board/conversations/logs`；config/chat/plugins 均已接真实后端，多出的 capabilities/board/conversations 是 hbot 自有真实面 | 已对齐（2026-11-27） |
| Bot 资料 | 每 Bot persona/systemPrompt/模型/知识/工具/权限/接入 | 每 Bot profile 可编辑；每 Bot `baseUrl` + API key（DPAPI/文件，读模型不回显）+ 连通性探针已接 | 已对齐（批次 1C）；未用真实模型网络请求验收 |
| 角色库 | 选角色 → 生成/套用到 Bot | 已能从启动侧进入 `StudioRoleLibrary`，并可写回指定 Bot 的 profile | 已对齐（M1） |
| 能力中心 | Agent 工具目录 + 平台能力库 + 插件目录 | 四 tab：声明、插件、平台目录、Agent 工具（内置/插件 + 风险） | 已对齐（批次 2D）；只列本轮装配，不等于运行时授权 |
| 平台接入 | 9 平台目录 + adapter action/control/events | 9 条目录全部 `native`；3 个原生平台 + 6 个新适配器（webhook / telegram / feishu / wecom / dingtalk / discord），六平台均支持出站附件 | 企业微信没有消息级原生引用；钉钉用 `sessionWebhook` 被动回复而非引用卡片；六平台真凭据 smoke 只备好 env-gated 用例，未用真实凭据跑过 |
| 工坊项目 | brief/success/version/channels/limits/policy/surface 可编辑 | `StudioProjectView` 已扩到 brief/success/version/channels/limits/policy/plan/artifacts/checks；前六项可编辑并持久化 | 已对齐（批次 1B） |
| 工作窗口 | plan/artifacts/checks/run ledger | 人工 plan/artifacts/checks 可编辑；新增只读自动汇总（Agent 工具步骤、发布/写文件制品、健康/评测检查） | 已对齐（批次 2A）；没有结构化 plan 事件，步骤来自工具历史 |
| 巡检 | 阈值/实例覆盖/通知/投递记录/自动恢复 | 阈值/实例覆盖/通知开关/自动恢复状态机 + 独立通知投递表（`0017`）+ Web 事件消费已落地 | 已对齐（批次 2B / P29）；投递只表示事件总线接收，没有 ack/重试，渠道仍只有站内 |
| Agent 面板 | plan 步骤/usage/cost/review/next/ledger/restore | 流式/工具卡/审批/Diff/取消/会话恢复；新增 usage/费用估算/清理弹层；账本已有命令 | 部分对齐（批次 2C/2E）；cost 依赖用户自填单价，restore 只恢复已落盘会话 |
| 全局日志 | 全部实例 + Bot 筛选 + 下载 | `全部 Bot` 合并视图 + 单 Bot 筛选 + 下载当前缓冲 | 已对齐（批次 2E）；下载不是数据库全量 |
| 会话分页 | 参考本身是内存列表 | 后端 `agent_sessions_page/prune` 已有；UI 已接“更多”游标 + 清理弹层（先预演再删除） | 已对齐（批次 2E） |
| 资源管理器 | —（hbot 自有面） | 新建/重命名/删除已接真实命令；路径预检、目录保护、标签/缓冲区同步 | 已对齐（批次 1A） |

### 2.1 本轮已修的“承诺内缺口”

- 启动侧角色库不再是 `HubUnavailable`，改为真实 `StudioRoleLibrary`。
- `ipc.ts` / `ipc-tauri.ts` / `ipc-mock.ts` 接上 `agent_sessions_page` 与 `agent_sessions_prune`；
  `agentStore` 增加 `sessionsHasMore` / `sessionsLoadingMore` / `loadMoreSessions()`；
  历史下拉出现“更多”，按 `updatedAt + sessionId` 游标追加并去重。
- 文档口径：`docs/13` 的 79/942 与 `docs/12` 的“完整迁移已收口”不再混用任务口径和功能口径。

### 2.2 批次 1–2 落地与真实边界（2026-11-29）

批次 1（P0）与批次 2（P1）代码已落地并通过全量闸门：

| 批次 | 已落地 | 已知边界 |
|---|---|---|
| 1A 文件树 CRUD | `file.create/rename/delete`、路径预检、目录保护、标签/缓冲区同步、Explorer lazy 分包；删除支持回收站与永久删除 | 永久删除需二次确认；没有回收站撤销 |
| 1B 工坊元数据 | brief/success/version/channels/limits/policy 可编辑；`.hbot/studio.json` 原子写 + `baseHash` 冲突；`write_internal_file` 修复 `.hbot/` 不可写 | 保存返回 surface + hash，前端必须再 `getStudioProject()` |
| 1C 每 Bot 模型端点 | `base_url`、DPAPI/文件 key、状态/清除/探针、Bot 级路由回落项目级 | 未用真实模型网络断言两 Bot 打各自端点；`bot_delete` 已补 key 清理 |
| 2A 自动汇总 | Agent 工具步骤 30、制品 80、检查 40；评测摘要 `.hbot/evaluations.json` | “Agent plan”实为工具历史步骤，不是结构化 plan 事件 |
| 2B 巡检 | 阈值/实例覆盖/通知/自动恢复 + `InspectionNotice` 事件 + `0013` 迁移 | 独立投递表与 Web 消费已在 2026-12-04 补齐；maxAttempts 语义仍需确认 |
| 2C usage/cost | 会话 token/回合累计、单价配置、面板费用估算 | 没有真实 provider 跑一轮验累计；restore 只恢复已落盘会话 |
| 2D 能力中心 | 插件/平台/Agent 工具目录 + `agent_tool_list` | 只列本轮装配，不代表运行时授权；插件坏/停用不进表 |
| 2E 日志/清理 | 全部 Bot 合并、下载当前缓冲、会话清理先预演再删 | 下载不是数据库全量；弹层确认删除副作用尚未端到端测试 |

闸门实测（2026-11-29）：`cargo test --workspace --tests` 125 targets / 2254 passed / 17 ignored / 0 failed；
`fmt`、`clippy -D warnings`、`gen --check`（119 文件）、`deps`（0 违规）全绿；
`npm -C apps/web run check` 全绿，首屏 JS `389664 / 400000 B`、gzip `124289 / 130000 B`、CSS `59939 / 60000 B`。
新增能力目录与清理弹层均改为 lazy chunk；首屏 CSS 只剩 61 B 余量，后续 UI 必须先拆样式再进。

### 2.3 批次 3 落地与真实边界（2026-11-29）

批次 3（P2）代码已落地并通过全量闸门：

| 批次 | 已落地 | 已知边界 |
|---|---|---|
| 3A 启动台 | `metrics_timeline`（1–168 小时按小时分桶，只返回有消息的桶）；`MetricPoint/MetricsTimeline` 契约；启动台 24 小时入站/出站柱状图 + 平台分布（按 `bot.platform` 真算） | 只有 store repository 测试与 Web 图表测试，没有 handler/命令层集成测试；消息曲线不补 0 点 |
| 3B Bot 接入 | `account/port/groups` 进入 `bots.json` 并脱敏回读；`bot_autostart_set`；项目打开成功后后台执行 `autostart_project` | 端口只做登记，不改变当前适配器连接方式；自动启动只有 `bots_doc` 单测，没有真实启动集成测试；启动失败只 `tracing::warn!` |
| 3C 关于页 | `app_info` 增加 `build`、`license`；设置页只读展示产品/版本/构建号/许可证/平台/数据目录 | 只读，没有更新检查入口 |

闸门实测（2026-11-29 批次 3）：`cargo test --workspace --tests` 125 targets / 2257 passed / 17 ignored / 0 failed；
`fmt`、`clippy -D warnings`、`gen --check`（122 文件 + 3 示例）、`deps`（0 违规）全绿；
`npm -C apps/web run check` 全绿（88 个测试文件 / 1002 tests），首屏 JS `392990 / 400000 B`、gzip `125153 / 130000 B`、CSS `59939 / 60000 B`；
UI 命令 86 条，Rust `sample_commands` 64 条；`hub-pages` 34.48 kB、`bot-detail` 29.97 kB、`settings-view` 16.45 kB。

### 2.4 批次 4 落地与真实边界（2026-11-29）

批次 4（六平台适配器）代码已落地：

| 平台 | 协议实现 | 已知边界 |
|---|---|---|
| 通用 Webhook | 本机 HTTP 监听；`X-HBot-Timestamp` / `X-HBot-Signature = HMAC-SHA256(secret, timestamp + "." + 原始正文)`；5 分钟重放窗口；出站 POST callback 同签名；附件以 `attachment {kind,name,base64}` 发出 | 没配 callback 时出站明确报错；附件源文件仍受 5 MiB 上限；`replyTo` 只是协议字段，不是平台引用能力 |
| Telegram | Bot API long-poll `getUpdates`；失败 1/2/4…30s 退避；`sendMessage` 带 `reply_to_message_id`；`sendPhoto` / `sendDocument` multipart 支持 caption 与被动回复 | 入站图片/文件只结构化 `file_id/fileName/fileSize/width/height`，不下载字节；caption 最多 1024 字符，超出明确报错 |
| 飞书 | 明文与 Encrypt Key 加密回调；`sha256(timestamp + nonce + verificationToken/encryptKey + body)`；`url_verification` 回 challenge；`tenant_access_token` 缓存；`/im/v1/images` / `/im/v1/files` 上传后按 `image/file` 发送，支持 `/messages/{id}/reply` | Encrypt Key 解密已在 loopback 验证，但**未接真实飞书后台回调**做端到端 |
| 企业微信 | GET `echostr` / POST XML 加密回调；`msg_signature = sha1(sort(token,timestamp,nonce,encrypt))`；AES-256-CBC + CorpID 校验；`media/upload` 后按 `image/file` 发送 | 应用消息/群聊消息 API 没有消息级原生 quote 字段；`reply_to` 明确拒绝，不用模板卡片 `quote_area` 冒充引用 |
| 钉钉 | Stream 模式 `connections/open` 换 endpoint/ticket；WS 收帧后 ACK；`oauth2/accessToken` 缓存；单聊 `batchSend` 用 `senderStaffId`；`reply_to` 用入站缓存的 `sessionWebhook`；`media/upload` 后图片/文件模板发送 | 路由表是进程内内存，重启后首次主动单聊发送会明确失败（不会拿 conversationId 冒充 userId）；没有确认原生引用卡片；附件扩展名按钉钉 media 限制（图片 jpg/gif/png/bmp，文件 doc/docx/xls/xlsx/ppt/pptx/zip/pdf/rar） |
| Discord | Gateway v10：`/gateway/bot` 或固定地址；`op:10 Hello` → `op:2 Identify` → 心跳；`MESSAGE_CREATE` 归一化；消息 POST 用 `payload_json` + `files[0]` multipart，支持 `message_reference` | 附件只走 REST 发送；Gateway 重连期间没有补发队列 |

运行时接入：`BotConfig` 增 `port/agentId/encryptKey/apiBase`；`bots_doc` 按平台校验必填字段并脱敏回读；`PlatformRouter` 从 3 个扩到 10 个平台；`platform_catalog` 六条全部改 `native` 并写明真实能力。Web 新建 Bot 的平台下拉与连接字段完全由 `platform_catalog.connection_fields` 驱动；Bot 详情可编辑非密钥连接字段与重设密钥（留空不改）。第 10 个平台 `custom` 是项目内自定义 Bot 运行时，见 [19-custom-bot-runtime.md](19-custom-bot-runtime.md)。

集成测试（`crates/hbot-adapters/tests/platforms_http.rs`，14 个 loopback 用例）：webhook 真监听 + HMAC 入站/出站、坏签名 401 不产事件、webhook base64 附件与签名、Telegram 假 long-poll 入站/出站、Telegram multipart 图片、飞书 challenge 与坏签名、飞书加密回调解密与坏密文 400、飞书上传 image_key 后发 image、企业微信 XML 加密回调解密、企业微信上传 media_id 后发 image、钉钉 Stream 换 endpoint/ticket 后真实 WS 握手 + CALLBACK ACK、钉钉单聊 `senderStaffId` 与 `sessionWebhook` 回复 + 图片 `sampleImageMsg`、Discord Gateway Hello/Identify/MESSAGE_CREATE、Discord `payload_json + files[0]` 文件上传。真实凭据 smoke 在 `tests/platforms_real.rs`，需要 env 变量，未用真实凭据跑过。

闸门实测（2026-11-29 六项边界收口）：`cargo test --workspace --all-targets` 134 suites / 2297 passed / 23 ignored / 0 failed；Web 88 文件 / 1003 tests；首屏 JS 394379 / 400000 B、gzip 125868 / 130000 B、CSS 59939 / 60000 B；`gen --check` 122 文件 + 3 示例一致；`deps` 0 violation（18 crate / 59 边）；`fmt`、`clippy -D warnings` 全绿。明细见 §7。

### 2.5 六项“尚未证明的边界”收口（2026-11-29）

| 边界 | 本轮真实结果 | 仍不能声称 |
|---|---|---|
| 六平台出站附件 | `OutboundFile` 统一校验绝对路径、普通文件、读前/读后 5 MiB；Telegram `sendPhoto/sendDocument`、Discord `payload_json + files[0]`、飞书上传 `image_key/file_key`、企业微信上传 `media_id`、钉钉 media + 图片/文件模板、Webhook base64；六个 runtime wrapper 有附件就走附件，读失败直接报错 | 企业微信/钉钉未测任意文件类型；钉钉扩展名按官方 media 限制；真实平台未跑 |
| 飞书 Encrypt Key | SHA-256 派生 AES key、`base64(iv || AES-256-CBC(plaintext))` 解密、签名密钥切到 `encryptKey`、`url_verification`/事件 token 继续校验、坏密文 400；loopback 加密事件测试通过 | 未接真实飞书后台回调；未验证真实 Encrypt Key 后台配置 |
| 企业微信/钉钉引用回复 | 企业微信确认没有消息级原生 quote 字段，`reply_to` 明确拒绝；钉钉用入站 `sessionWebhook` 做真实被动回复，过期/缺失明确失败 | 两家都没有“原生引用卡片”；钉钉回复不是引用 UI |
| 钉钉单聊 sender 映射 | 从 CALLBACK 提取 `senderStaffId` / `sessionWebhook` 存进程内路由表；单聊 `batchSend` 用 sender，不使用 conversationId；测试断言 `userIds=["staff-1"]` 且不出现 `cid-dm-1` | 路由表不持久化；重启后首次主动单聊发送会明确失败，需用户再发一条消息建立映射 |
| Telegram 入站媒体 | `NormalizedInbound.attachments` 结构化图片/文件元数据；无 caption 不再丢弃；图片取最大档；payload 带 `attachments` | 只给平台 `file_id`，不下载字节、不落宿主文件；语音/视频/贴纸未结构化 |
| 真实凭据 smoke | `tests/platforms_real.rs` 六个 env-gated `#[ignore]` 用例，Telegram getMe、飞书 tenant token、企业微信 gettoken、钉钉 accessToken、Discord users/@me、Webhook 签名 POST；无凭据时只打印缺哪个变量并跳过 | 当前没有用户提供的任何真实 token / appId / secret / 公网回调，**六项 smoke 全部未真实执行**，不能算通过 |

钉钉 `media_base` 默认 `https://oapi.dingtalk.com`；`bots.json` 的 `apiBase` 只覆盖 v1 API 根，不自动改 media 上传根。自定义 OAPI 代理部署需要在适配器配置里显式设置 `media_base`，当前 Web 连接字段还没有暴露这一项。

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
- **补充（2026-11-29，批次 1C）**：每 Bot `model.baseUrl` 与 API key（Windows DPAPI / 其它平台 `file` 0600；任何读模型不回显正文）、`bot_secret_set/status`、`bot_model_test` 已落地；Bot 级端点+key 同时存在才走 Bot 路由，缺一项回落项目 `agent.json`，都有端点/key 但无模型名时明确报错不猜。`bot_delete` 现在会同步清理 key 文件。

### M2（任务 #108）工坊项目 surface 持久化

- `StudioProjectView` 扩到 brief/success/version/channels/limits/policy/surface。
- `studio_surface_set` 持久化；8 个 surface 从“只读派生”变“可编辑状态”。
- 迁移：旧项目从 manifest/文件推导一次，之后以持久化状态为准。
- **进度（2026-11-27）**：`surface` 已持久化到 `.hbot/studio.json`（`studio_surface_set`，未知值 -32002、`baseHash` 冲突 -32003、未知字段保留、损坏文件回落 `workbench` 并带 `studioError`）；项目页切换工作面即写回，打开项目时恢复上次工作面。brief/success/version/channels/limits/policy 仍是只读派生。
- **补充（2026-11-29，批次 1B/2A）**：brief/success/version/channels/limits/policy 已可编辑，`studio_project_set` 走 `.hbot/studio.json` 原子写与 `baseHash` 冲突；工作窗口增加只读自动汇总（Agent 工具步骤、发布/写文件制品、健康/评测检查）与评测计数摘要。

### M3（任务 #106）平台、知识、评测与 Agent 账本

- 平台：9 平台**适配器与能力目录**（批次 4 后全部 `native`），按平台真实能力标注；六个新适配器支持文本与出站附件，不伪造企业微信/钉钉的引用卡片。
- 知识：真实知识源、索引、检索、引用与测试；先做本地文件/URL 源，不引入 Node。
- 评测：真实用例、执行、判据、报告；禁止按 index 造 pass/fail。
- Agent 账本：run ledger、usage/cost、restore；审批/审计仍按完整动作。
- 巡检：阈值、实例覆盖、通知、投递记录、自动恢复状态机。
- **进度（2026-11-27）**：平台 9 条目录、知识检索（只读 profile 登记的项目内文本，关键词打分 + CJK bigram，路径越界/不可读进 `sources.error`）、知识评测（`.hbot/eval/cases.json` 逐条真查、按 `expect` 片段判定）、Agent 运行账本（`source='agent'` 日志按会话短前缀聚合工具成功/失败、轮失败/取消与 token）已落地。
- **补充（2026-11-29，批次 2A–2E）**：巡检阈值/实例覆盖/通知/自动恢复（10s tick 真实拉起、恢复记录表 `0013`）、会话 usage 累计与用户自填单价费用估算、能力中心四 tab + `agent_tool_list`、全局日志合并/下载、会话清理预演均已落地。仍缺：真实 provider 验 usage。
- **补充（2026-12-04，巡检通知闭环）**：新增 `0017_inspection_notifications` 独立投递表，`delivered` / `failed` 由事件总线实际订阅者数决定；`InspectionSnapshot.notifications` 暴露最近 50 条，Web 状态栏和巡检页消费 `InspectionNotice` 并显示投递记录。
- **补充（2026-11-29，批次 3A–3C）**：启动台 24 小时入站/出站消息曲线与平台分布、Bot `account/port/groups` 元数据与随项目自动启动、`app_info` 构建号/许可证与设置页关于块已落地。消息曲线只有 repository 单测，自动启动只有 `bots_doc` 单测。
- **补充（2026-11-29，批次 4 与六项边界收口）**：webhook / telegram / feishu / wecom / dingtalk / discord 六个适配器真实落地并接入 `PlatformRouter`；`port` 对 webhook / 飞书 / 企业微信是真实监听端口。本轮再补：六平台出站附件、飞书 Encrypt Key 加密回调、钉钉单聊 `senderStaffId` + `sessionWebhook` 被动回复、Telegram 入站图片/文件结构化元数据。企业微信没有消息级原生引用，钉钉没有确认原生引用卡片，均按真实能力明确拒绝或走被动回复。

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
3. **闸门**：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --tests`、`cargo run -p xtask -- gen --check`、`cargo run -p xtask -- deps`、`npm -C apps/web run check` 全绿。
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

---

## 7. 闸门实测记录（2026-11-29）

| 批次 | 基线 | Rust tests | Web tests | 首屏 JS / gzip / CSS | gen / deps |
|---|---|---|---|---|---|
| 3 | `7be3854` | 125 / 2257 / 17 / 0 | 88 / 1002 | 392990 / 125153 / 59939 | 122 + 3 / 0 |
| 4 | 工作树（未提交时测得） | 126 / 2288 / 17 / 0 | 88 / 1003 | 394379 / 125868 / 59939 | 122 + 3 / 0 |
| 5 | 工作树（六项边界收口，未提交） | 134 / 2297 / 23 / 0 | 88 / 1003 | 394379 / 125868 / 59939 | 122 + 3 / 0 |

单位为字节；`Rust tests` 四段依次为 target（或 suite）数 / passed / ignored / failed。批次 4 与批次 5 都通过 `cargo fmt --all -- --check` 与 `cargo clippy --workspace --all-targets -- -D warnings`。批次 5 的 23 ignored 里有 6 个是新增的真实凭据 smoke；当前没有凭据，它们只验证了编译与跳过路径，没有真实通过。
