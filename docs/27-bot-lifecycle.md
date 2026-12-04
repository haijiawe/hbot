# 27 · Bot 生命周期补齐（P9–P27）

- 状态：P27 自动闸门已通过（2026-12-01）；QQ 真实账号历史收发、`webhook` / `telegram` / `feishu` 三个非 QQ 适配器的真实 runtime 链路已验收；新入站的 QQ `sender_id` 列落库仍待下一条真实 QQ 消息复验。
- 前置：[21-bot-first-ui.md](21-bot-first-ui.md)、[22-bot-ui-audit.md](22-bot-ui-audit.md)、[25-bot-worldbook.md](25-bot-worldbook.md)、[26-bot-armor.md](26-bot-armor.md)。
- 范围：P9–P11 一次补完三个仍会让 Bot“停在半成品”的缺口，P12–P27 继续收口运行现场、联调、设置写边界、旧 Hub 残留、远程 runtime、运行诊断、外部平台全链路、真实模型、角色扮演素材流转、远程凭据、真实渠道账本与跨适配器运行时验收：
  1. P9：空项目能创建第一张角色卡，编译顺序可编辑；
  2. P10：`hbot.json` 的 `capabilities` / `permissions` 有结构化编辑器与强类型写盘；
  3. P11：新版渠道面能编辑当前 Bot 的平台与连接参数，不再只能打开 `bots.json` 手改；
  4. P12–P16：补齐启动页、运行时联调、设置面写边界、自动启动反馈、旧 Hub Bot 页物理清理，并做双项目切换真实桌面验收；
  5. P17：可连接的远程 runtime、完整运行诊断事件流、外部平台全链路回归与真实模型联调；
  6. P18：角色扮演试聊接入四类白名单工具调用；
  7. P19–P22：诊断落盘、角色卡/世界书导入导出、远程 runtime 会话内自动重连、全量闸门与文档收口；
  8. P23–P25：远程 runtime 凭据加密持久化、角色卡/世界书系统文件选择器、PNG 内嵌世界书导出 JSON；
  9. P26：真实渠道账本（`bot_history`）、QQ 真实账号收发验收、平台发送者 ID 落库、角色扮演逐轮快照；
  10. P27：`webhook` / `telegram` / `feishu` 真实 runtime 链路、跨平台玩家标识、`hbot check` 平台名单与飞书被动回复目标修正。
- 本批已收口：角色卡/世界书导入导出、跨 Bot 复用、角色扮演工具调用、远程 runtime 会话内自动重连、运行诊断落盘、远程凭据持久化、系统文件选择器、PNG 内嵌世界书导出、QQ 官方机器人真实账号收发与渠道账本、旧行 `senderId` 读取回填、角色扮演记忆/变量逐轮快照、三个非 QQ 适配器的真实 runtime 收发。飞书 / 企微 / 钉钉 / Discord 的真实公网凭据、工具审批 UI 与原生 TLS 仍是边界。
- 命名变更（2026-12-02）：本文历史章节里的「设置面 / Bot 设置」现在在 UI 中叫 **「Bot 本体」**，是工坊第一个工作面；入口代码也显示在该面。`settings` 只是内部 surface key，不再是用户可见名称。

## 1. 问题

P8 之后，角色扮演编辑、世界书、会话、护甲都可用，但完整生命周期仍有三处断点：

- **首张卡**：空项目进入角色扮演只能看到空态提示，没法从 UI 创建第一张卡；用户只能去 `cards/` 手写 JSON。编译顺序只读，想调整 system 里角色卡、世界书、记忆的先后只能改文件。
- **能力与授权**：`hbot.json` 是强类型清单，但新版能力页只能看“已声明能力”，不能声明或改权限；旧 Hub 的编辑入口也不是结构化表单。用户要开 `ctx.ai`、HTTP 主机或设备子能力，只能手改 JSON。
- **渠道**：新版渠道页只读 `bots.json`，能判“起不起得来”，但不能改平台、地址、端口和凭据；用户仍要回到旧 Hub 或直接编辑文件。旧 Hub 有字段表单，但不是当前 Bot 页面的一部分。

## 2. P9：首张角色卡与编译顺序

### 2.1 契约

新增 `BotRoleplayCardDraft`：

```text
name / description / personality / scenario / firstMes / mesExample /
systemPrompt / postHistory / creatorNotes / tags
```

新增命令 `BotRoleplayCardCreate { bot_id, draft, base_hash }`，wire 名
`bot_roleplay_card_create`，返回 `BotRoleplaySaveResult`（复用现有保存结果与备份语义）。

### 2.2 只新建，不覆盖

`crates/hbot-rpc/src/app/roleplay/edit.rs` 的 `create_card` 按以下顺序拒绝：

- 配置里已有非空 `character`；
- 项目里已有可用角色卡；
- 角色扮演配置 `enabled=false`；
- 名字为空；
- 描述与开场白同时为空（新建一张没有内容的卡没有意义）。

通过后：

1. 把 draft 展开成 Chara Card V2：`spec = "chara_card_v2"`、`spec_version = "2.0"`，
   `data` 内包含 V2 字段与 `alternate_greetings`；
2. 写前用 `parse_card` 验证生成物；
3. 写入 `cards/<安全化名字>.json`，同名自动递增 `-2`、`-3`；
4. 再通过 `save_section` 只合并 `character`，保留配置里的 `armor`、`user_name`、`world` 等字段；
5. 配置写入冲突时删除刚写的孤儿卡，避免留下“文件在、配置不认”的半张卡。

### 2.3 前端

- `roleplay-editors.tsx` 新增 `FirstCardWizard`：空态可填名字、描述、性格、场景、开场白、示例对话、系统提示、作者注、标签，提交带 `configHash`。
- `roleplay-cockpit.tsx` 的 `InactiveView` 只在“未配置”时显示“创建第一张角色卡”；配置过但未启用时不显示，避免把禁用状态误当成空项目。
- `SettingsEditor` 增加编译顺序编辑：`PROMPT_BLOCK_LABELS`、`draft.promptOrder`、上移/下移/恢复默认；保存只提交 `prompt_order`。提示词页文案改为“顺序可在编辑编译设置里调整”。
- “恢复默认”写回核心 `PromptBlock::ALL` 的默认顺序，而不是“打开编辑器时的当前值”；否则自定义过顺序后再点恢复默认会没有反应。真实桌面验收发现了这个语义错误，已补 `DEFAULT_PROMPT_ORDER` 与回归测试。

## 3. P10：能力与授权结构化编辑

### 3.1 契约

新增 `BotManifestSaveResult { capabilities, manifestHash, restartRequired }`。
新增命令 `BotManifestSet { bot_id, capabilities, permissions, base_hash }`，wire 名
`bot_manifest_set`。两个 JSON 字段使用 `#[ts(type = "Record<string, unknown>")]`，
因为 `serde_json::Value` 没有 TS 实现。

### 3.2 写盘语义

`crates/hbot-rpc/src/app/handlers/bots/config.rs`：

1. 读取当前 `hbot.json`；
2. 只替换 `capabilities` 与 `permissions`；`name`、`entry`、`persona` 等其他已声明字段保留；
   序列化会按核心结构重新排版，不保留原文件的键顺序；未知顶层字段由 `deny_unknown_fields` 拒绝；
3. 按核心强类型重新反序列化为 `Manifest`，跑 `Manifest::validate`；
4. 校验失败直接返回，文件一个字节不动；
5. 用 `base_hash` 原子写，外部改过清单返回冲突；
6. 写盘成功后返回 `capabilities_of(&manifest)`。

Bot 正在运行时允许保存，但返回 `restartRequired=true`：声明是启动期装配的，不能假装热更新。
`Manifest::validate` 从私有改为 `pub`，让命令处理器能在写盘前验证内存中的修改。

### 3.3 前端

`manifest-editor.tsx`：

- 常用布尔能力勾选：KV、对话历史、SQLite、会话状态、读/写项目文件、模型调用、主动发消息；
- HTTP 主机、设备子能力、设备可操作应用；
- 高级 JSON 完整编辑 `capabilities` / `permissions`，覆盖定时器、作业、Webhook、通知；
- 保存前本地先解析 JSON 对象，再交后端完整校验；
- 不把“声明”画成“已就绪”；运行中提示重启生效。

`capabilities-view.tsx` 从 `run-store` 取当前 `botId`，读取 `hbot.json` 与 `getBotProfile` 的
`manifestHash`，保存成功后刷新清单并提示重启。`capabilities.css` 补编辑器与两列布局。

## 4. P11：渠道配置编辑

### 4.1 只编辑当前 Bot，不新建第二个身份

这个产品是「一个项目 = 一个 Bot」，新建 Bot 属于项目初始化，不在渠道面顺手造第二个身份。
`channels-view.tsx` 的每一行增加“编辑接入”，打开 `channel-editor.tsx`，对已存在的 Bot 走
`bot_update`：

- 只带 `name` / `platform` / `connection`，不带 `profile`，因此人设、模型、工具授权不会被渠道保存覆盖；
- 平台选项来自 `platform_catalog` 的 `status = native`；目录读不到时回退当前平台与三个老平台；
- 连接字段由 `connectionFields` 决定，`local` 明确写“不连接任何外部平台”；
- 密钥（token / clientSecret / encryptKey）只写不读：输入框每次为空，留空 = 不修改，填了才提交；
- 端口校验 1..65535，分组按行拆分并交给核心去重；
- 保存带 `botsHash`，外部改过 `bots.json` 返回冲突；
- 保存成功后重读 `bots.json` 并刷新运行态 Bot 列表。

### 4.2 为什么不在渠道页显示凭据

`BotConnectionView` 是脱敏投影，不含 token / secret；核心也没有“读回渠道密钥”的命令。
编辑器因此只显示非密钥字段，密钥留空即保持原值。这是安全边界，不是表单缺字段。

## 5. 自动闸门

- Rust：
  - `cargo fmt --all -- --check` 通过。
  - `cargo clippy --workspace --all-targets --all-features -j 2 -- -D warnings` 通过。
  - `cargo run -p xtask -- gen --check`：148 个生成文件 + 3 个示例 `hbot.d.ts` 一致。
  - `cargo test --workspace --tests -j 2`：结果见下方“验证记录”。
- Web：`npm run check` 通过。
  - 93 个测试文件 / 1040 用例全部通过。
  - 首屏 JS 395,585 B（预算 400,000 B），gzip 126,295 B（预算 130,000 B），首屏 CSS 59,279 B（预算 60,000 B）。
- 定向测试：
  - `create_first_card_writes_v2_json_and_config_then_reads_active`
  - `create_first_card_refuses_existing_card_and_removes_orphan_on_conflict`
  - `bot_manifest_set_validates_types_and_writes_only_capability_blocks`
  - `roleplay-cockpit.test.tsx` 17 用例（含“恢复默认写回核心默认顺序”）
  - `manifest-editor.test.tsx` 2 用例
  - `channel-editor.test.tsx` 3 用例
  - `bot-home.test.tsx` 6 用例（含渠道卡片跳 `channels`）

## 6. 已知边界

- 角色扮演对话仍没有工具：`bot_chat` 的角色扮演请求 `tools: Vec::new()`。声明了能力不等于角色扮演能调用工具；工具接入需要另做 allowlist、审批与出站限制。
- P10 只写 `hbot.json`，不负责渠道凭据；渠道密钥在 `bots.json`，只写不读。
- P11 只编辑已存在的 Bot，不提供“新建 Bot”；新建仍属于项目初始化/旧 Hub 流程。
- 渠道保存只证明配置写对并通过核心校验，不等于平台已连通；真实平台连接仍需启动 Bot 并观察适配器状态。
- 角色卡/世界书导入导出与跨 Bot 复用已由 P20 补齐，PNG 内嵌世界书导出由 P25 补齐；自动变量/记忆逐轮备份由 P26 补齐（见 §15）。
- 本轮没有自动提交 Git；P1–P11 改动仍在工作树。

## 7. 验证记录

### 7.1 全量自动闸门

- `cargo fmt --all -- --check`：通过。
- `cargo clippy --workspace --all-targets --all-features -j 2 -- -D warnings`：通过。
- `cargo run -p xtask -- gen --check`：148 个生成文件 + 3 个示例 `hbot.d.ts` 一致。
- `cargo test --workspace --tests -j 2`：129 个测试二进制，2458 passed / 23 ignored / 0 failed。
- `npm run check`：93 个测试文件 / 1040 passed；首屏 JS 395,585 B（预算 400,000 B），gzip 126,295 B（预算 130,000 B），CSS 59,279 B（预算 60,000 B）。

### 7.2 真实桌面：首张角色卡

在临时项目 `p12-blank`（标准脚手架，空 `.hbot/roleplay`）里，从“开发 → 角色扮演”进入未配置态：

- 空态显示“创建第一张角色卡”，不显示示例角色。
- 填写角色名、标签、开场白、描述、性格、场景、示例对话、System Prompt、作者备注，点“创建并启用”。
- 写到 `cards/验收首卡.json`，文件是 Chara Card V2（`spec: chara_card_v2`、`spec_version: 2.0`），标签拆成数组，示例对话保留 `<START>`。
- 配置只合并 `{ "character": "cards/验收首卡.json" }`，没有覆盖其他字段。
- 驾驶舱立即进入已启用态，显示角色卡摘要、0 条世界书、0 条记忆、0 个正则和 system 393 tok。
- 真实桌面 1280 宽复验发现摘要卡把四格指标和姓名挤在同一行，四字角色名被拆成两行；已改成 `flex-wrap` + 姓名区最小宽度 220px，窄时指标换到下一行。复验标题单行 238×31，指标四列 520 宽，不再挤名字。
- 试聊面板出现角色卡开场白“首卡开场：灯还亮着，等你把故事接下去。”，来源标为 `roleplay:first_mes`。

### 7.3 真实桌面：编译顺序与“恢复默认”

- 在提示词页打开“编辑编译设置”，把 `world_before` 上移到 `persona` 前面并保存。
- 配置写入 `prompt_order: ["system","world_before","persona",…]`，保存提示带写前快照。
- 重新打开编辑器时发现“恢复默认”是灰的：原实现把它绑定到“打开编辑器时的顺序”，自定义过顺序后无法恢复。
- 修复为写核心默认顺序后，重新构建桌面；真实桌面再打开，按钮可用，点击并保存，配置回到
  `["system","persona","world_before","character_description",…,"post_history"]`。

### 7.4 真实桌面：能力声明（P10）

在既有验收项目 `project-desktop` 中：

- 从启动页“开发这个 Bot”→“工具与能力声明”→“编辑声明与授权”。
- 勾选“主动发消息”并保存，UI 提示“已保存；清单已通过核心校验，下次启动使用新声明。”。
- `hbot.json` 的 `capabilities.ctx.send` 从 `false` 变 `true`，能力计数 3 → 4。
- 再次打开编辑器取消勾选并保存，`send` 回到 `false`。
- 核心重写清单时会补齐显式默认字段（如 `permissions.device: null`、`capabilities.state.sql: false`），并重新排版；这与“未知字段不保留键顺序”的文档边界一致。

### 7.5 真实桌面：渠道配置（P11）

- 修复了入口错位：`bot-dev-home.tsx` 的“渠道与适配器”原先跳到 `capability`，现改为独立 `channels` surface；后端 `SURFACES`、前端 `StudioSurface` 同步扩到 10 项。
- 真实桌面从“开发 → 渠道与适配器”进入渠道页，页面显示当前 Bot、平台 `local · 不连平台`、1 条声明。
- 点“编辑接入”打开 `channel-editor`：只改名称/平台/连接，文案明确“不动人设、模型和授权”；平台下拉来自 `platform_catalog` 的 native 列表。
- 切到 OneBot 11 时出现“回调地址 / WebSocket 地址、平台账号、分组 / 群号”，并显示默认 `ws://127.0.0.1:3001`；切回 local 后连接字段消失并明确“不连接任何外部平台”。
- 保存后 `bots.json` 仍只有 `id` / `name` / `platform: local`，`profile` 没有进入 `bots.json`，也没有被覆盖；保存前的 `bots.json` 已单独备份。
- 这只证明配置写对并通过核心校验，不证明平台真实连通；真实平台仍需启动 Bot 观察适配器状态。

### 7.6 验收环境说明

- 真实桌面验收项目在系统临时目录，不在仓库内；截图和备份也在临时目录。
- P10/P11 验收后，`project-desktop` 的 `hbot.json` 与 `bots.json` 已从验收前备份还原；保存后的副本保留为 `p12-hbot-after-p10.json`、`p12-bots-after-p11.json`，用于对照“只改声明/连接”的写盘结果。
- 构建顺序：先 `npm run build`，再 `cargo build -p hbot-desktop -p hbot-cli -j 2`。桌面二进制内嵌 `apps/web/dist`，只重建 Web 后重启桌面不会换前端；只重建 desktop 也不会更新 runtime `target/debug/hbot.exe`。
- 验收没有提交 Git，没有 reset/revert 用户改动。

## 8. P13：启动页运行现场与唯一配置入口

### 8.1 目标

P12 把“当前 Bot”放上了启动页，但配置仍能在旧 Hub 和新版工坊两处进入，启动页也还缺运行现场：适配器只显示平台名，模型/端点不可核对，不能重启、不能复制诊断、打不开项目目录。P13 把职责定死：

- **启动页**是当前 Bot 的运行控制台：看状态、看适配器健康、看模型/端点、试聊、重启、复制诊断、打开项目文件夹；
- **工坊设置面**是唯一配置入口：人设、系统提示、模型、端点、密钥、自动启动；
- **渠道面**只负责平台接入与连接参数；
- 旧 Hub 的 `Bot 实例` 导航入口退役，不再形成第二套 Bot 配置入口。

### 8.2 入口收口

- `botdeck-sidebar.tsx` 的 `RUN_NAV` 删除 `Bot 实例`；原“设置”改名“宿主设置”，避免和 Bot 设置混淆。
- `botdeck-header.tsx` 的 `settings` 页标题同步为“宿主设置”。
- `hub-inspection.tsx` 空项目链接从“去 Bot 列表”改为“去启动页”（`overview`）。
- P13 时只退役了可见入口，`HubBots`、`HubPageView` 的 `'bots'` case 与 `HubOverview` 的“管理 Bot”死链接仍是休眠代码；P16 已把它们物理删除（见第 11 节）。

### 8.3 启动页：6 项事实卡与运行设置

`bot-run-home.tsx` 的事实卡从 5 项扩到 6 项：

1. 平台适配器：使用 `listAdapters()` 的 `connected/detail/endpoint`，不再只显示平台名；本地 `local` 平台显示“已连接 · 本地试跑通道已订阅，不连任何平台”；
2. 模型 / 密钥摘要：显示 provider/model 与密钥“已配置/跟随宿主”，不展开密钥正文；端点完整值放在侧栏“运行设置”里；
3. 运行位置：明确当前仅本机 runtime，服务器部署仍是占位；
4. 已运行：按启动时间实时计时；
5. 队列 / 失败：读取运行态队列与失败计数；
6. 最近更新：取当前 Bot 配置的最近写入时间。

侧栏新增“运行设置”卡：模型、端点、密钥、适配器、自动启动开关、复制诊断；另有运行日志、巡检告警入口。配置按钮、开发页“Bot 设置”卡都指向 `settings` 面。

运行中提供“重启”：先 `stop()`，确认 `runStore.error` 为空后再 `start()`，不把“停止失败”伪装成重启成功。自动启动通过 `setBotAutostart(botId, next, botsHash)` 写 `bots.json`，仍走哈希冲突检测。

新增“打开项目文件夹”：`crates/hbot-desktop/src/lib.rs` 增加 `project_reveal` Tauri 命令，只取宿主 `active_project()`，不接受前端任意路径；Windows 用 `explorer`、macOS 用 `open`、Linux 用 `xdg-open`。前端由 `ipc-tauri.ts` / `ipc.ts` 导出 `revealProjectFolder()`；启动页项目路径改成按钮，失败写入运行设置错误区。

### 8.4 设置面：`settings` 成为第 11 个工坊面

- `crates/hbot-rpc/src/app/studio_state.rs` 的 `SURFACES` 从 10 项扩到 11 项，加入 `settings`；
- `apps/web/src/features/studio/studio-pages.tsx` 增加 `StudioSurface='settings'`、设置 tab，并 `lazy()` 加载 `BotSettingsView`；
- `apps/web/src/features/workbench/bot-settings-view.tsx` 从 `useRunStore` 取当前 Bot，`getBotProfile` 后渲染 `<BotConfig embedded onSaved={setProfile} />`；空项目、读取失败、加载中都有独立状态；
- `apps/web/src/features/hub/bot-detail.tsx` 的 `BotConfig` 改为导出并增加 `embedded?: boolean`：标题“Bot 设置”，隐藏重复的 `bd-connection-box`，顶部显示自动启动块，不显示删除按钮，底部说明“一个 Bot 绑定一个项目；这里只改配置，不删除项目”。连接仍只在 `channels` 面编辑。

### 8.5 试聊边界

启动页对话标题改为“和这个 Bot 试聊”，文案明确“本地试聊、不接工具、不经过 Agent 会话、不代表渠道实际收发”。真实链路仍依赖渠道配置、适配器状态与日志，没有伪装成 Agent/渠道对话。

### 8.6 首屏预算

引入设置面后，首屏一度到 401,234 B，超过 400,000 B 预算。为守住预算：

- `BackgroundRuntimes` 拆到 `bot-background-runtimes.tsx` 并懒加载；
- 诊断文案拆到 `bot-diagnostics.ts`，点击时才 `import()`；
- 最终首屏 JS 399,709 B（预算 400,000 B），gzip 127,384 B（预算 130,000 B），CSS 59,279 B（预算 60,000 B）。

余量只剩 291 B，后续任何首屏代码增加都要先拆分或优化。

### 8.7 验证记录

- Web：`npm run check` 通过，93 文件 / 1045 passed；首屏数字见 8.6。
- Rust：`cargo fmt --all -- --check` 通过；`cargo clippy --workspace --all-targets --all-features -j 2 -- -D warnings` 通过；`cargo run -p xtask -- gen --check` 148 文件 + 3 示例一致；`cargo test --workspace --tests -j 2` 129 bins / 2458 passed / 23 ignored / 0 failed；`cargo test -p hbot-rpc --lib studio_state` 8 passed。
- 构建：`npm run build` 通过；`cargo build -p hbot-desktop -p hbot-cli -j 2` 通过；`apps/web/dist`、`target/debug/hbot-desktop.exe`、`target/debug/hbot.exe` 均为 P13 产物。
- 真实桌面（`project-desktop`）：
  - 侧栏为 `["当前 Bot","巡检告警","运行日志","平台接入","能力中心","角色库","宿主设置","作业看板","设计文档"]`，无 `Bot 实例`；
  - 启动页显示 6 项事实卡；运行时适配器为“已连接 · 本地试跑通道已订阅，不连任何平台”；已运行 52 秒、队列/失败 0/0；
  - 重启观测到 `已停止 → 运行中`；复制诊断为“诊断信息已复制；不含密钥正文。”；打开项目文件夹无错误；
  - 设置面标题“Bot 设置”，`.bd-connection-box` 数量 0，自动启动存在，删除入口不存在；390 宽 `innerWidth=390`、`scrollWidth=390`，无横向溢出；
  - 自动启动实测：点击后 `bots.json` 写入 `"autostart": ["11111111-1111-4111-8111-111111111111"]`，再点击关闭后移除。嵌入式 `BotConfig` 没有成功提示文案，但按钮状态从“随项目自动启动”切到“关闭随项目自动启动”并回切。
- 设置面测试曾失败：`StudioProjectPage` 的 `activeSurface = surface ?? surfaceState` 使测试中固定的 `surface="workbench"` 覆盖本地选择。测试改为先断言 `onSurface('settings')`，再 `rerender(view('settings'))` 模拟外壳回传；真实桌面已证明外壳路径可正常打开设置面。

### 8.8 已知边界

- 启动页试聊仍是 `bot_session_*` + `bot_chat` 的本地试聊，`bot_chat` 的 `tools` 是空数组，不落库、不经过 Agent、不走渠道；真实 Agent/渠道对话尚未接入。
- 服务器/非本机 runtime 仍是占位；运行指标只有事实卡、日志/巡检入口和诊断，没有完整事件流或 token 下钻。
- `BotRuntimeView` 没有 `last_error`；诊断里的“最近错误”取 `runStore.error`，不是完整运行事件。
- 旧 Hub 的 `HubBots` / `HubOverview` / `HubPageView` 的 `'bots'` 分支在 P13 时仍是休眠代码；P16 已物理删除，见第 11 节。
- `BotConfig` embedded 保存已不再提交隐藏的 `connection`（P15，见第 10 节）；P16 加了“设置面打开期间连接变化”的组件级 rerender 回归，但多进程并发写仍靠 `botsHash` 冲突检测兜底。
- 启动页对话仍不显示渠道实际收发状态，渠道连通性以适配器状态与运行日志为准。
- P1–P15 改动仍在工作树，没有自动提交 Git。

## 9. P14：启动页运行时联调

### 9.1 目标

P13 的启动页对话仍是本地试聊：`bot_session_*` + `bot_chat`，`tools` 为空，不经过 Agent，也不走渠道。旧底部面板的“试跑”早就能用 `bot_inject` 打进真实 runtime，但入口不在当前 Bot 启动页。P14 把两条路径并列，而不是用联调替换本地试聊：

- **本地试聊**：保留 P5 的 `.hbot/bot_sessions` 持久化，适合反复推演人设与提示词；
- **运行时联调**：读 `bot_conversations`，用 `bot_inject` 注入模拟入站消息，回复从运行日志的 `[reply] ` 行投影；适合验证“启动后的真实消息链路有没有接住”。

### 9.2 面板与边界

- `bot-chat-panel.tsx` 增加“本地试聊 / 运行时联调”两个 `role=tab`；两个面板共用一张对话卡，切换不丢失本地会话、输入和滚动位置。
- `bot-live-trial.tsx` 懒加载，首屏不加载它；只有切到“运行时联调”才请求 chunk。
- 联调面板不替用户启动或停止 Bot：Bot 没跑时只提示“先在页头启动”，不发任何命令；启停仍由启动页头部唯一主按钮负责。
- “开始联调”调用 `bot_conversations`；没有会话时提示先停止再启动，让 `local` 平台重建会话。返回多个会话时显示下拉选择，默认第一条；注入使用当前选中的 `conversationId`。
- 注入调用 `bot_inject { botId, conversationId, text }`，与真实平台消息共用 supervisor 的去重、落库和串行队列；注入成功后显示“已注入，等待回复”，20 秒没有 `[reply] ` 行时提示看运行日志、模型配置或渠道状态。
- 回复只投影 `repliesOfBot(logs, botId)` 的最近 8 条；没有会话时不展示上一次运行的旧回复。非 `local` 平台明确提示“回复可能只走外部渠道，这里不保证显示”。
- Bot 停止、重启或切换 Bot 时，联调会话状态清空，避免继续向旧 `conversationId` 注入。

### 9.3 两种对话的差别

| | 本地试聊 | 运行时联调 |
| --- | --- | --- |
| 命令 | `bot_chat` | `bot_inject` |
| 会话 | 项目内 `.hbot/bot_sessions/`，刷新可继续 | runtime 已登记的会话，来自 `bot_conversations` |
| 经过 Agent | 否 | 是，走 supervisor 队列 |
| 走渠道 | 否 | 只保证 runtime 链路；外部平台是否连通看适配器 |
| 回复来源 | 模型或角色卡首条消息 | 运行日志的 `[reply] ` 行 |
| 用途 | 推演人设、提示词、世界书 | 验证启动后的真实入站/出站链路 |

### 9.4 首屏预算

`BotLiveTrial` 是独立懒加载 chunk（约 4.27 kB，gzip 约 1.99 kB）；`bot-chat-panel` 本身也是懒加载块。首屏数字没有增加：

- 首屏 JS 399,709 B / 预算 400,000 B；
- 首屏 gzip 127,384 B / 预算 130,000 B；
- 首屏 CSS 59,279 B / 预算 60,000 B。

首屏只剩 291 B 余量，后续仍应默认懒加载。

### 9.5 验证记录

- Web：`npm run check` 通过，94 文件 / 1049 passed；`bot-live-trial.test.tsx` 4 个用例覆盖未启动不发命令、单会话注入与日志回复、多会话选择、注入失败保留输入。
- 构建：`npm run build` 通过；`cargo build -p hbot-desktop -p hbot-cli -j 2` 通过；`apps/web/dist`、`target/debug/hbot-desktop.exe`、`target/debug/hbot.exe` 已更新为 P14 产物。
- 真实桌面（`project-desktop`，1280×800）：
  - 启动 Bot 后切到“运行时联调”，点“开始联调”显示 `会话：private · local:default`；
  - 注入 `/count` 后，回复区出现 Bot 的原生回复“你已经说过 1 句了。”，证明消息确实走了 runtime，而不是本地试聊；
  - 停止后联调面板回到“开始联调”，重启后不保留旧 `conversationId`，需要重新读取会话；
  - 390 宽 `innerWidth=390`、`scrollWidth=390`，无横向溢出；
  - 截图：`p14-live-reply-1280.png`、`p14-live-390.png`、`p14-live-restart-1280.png`（在验收临时目录）。
- Rust 代码本批没有改动；P13 的 Rust 全量闸门仍有效，P14 未重复跑全量 `cargo test`，避免把“前端改动”说成“Rust 重新验证”。

### 9.6 已知边界

- 联调只显示运行日志里的 `[reply] ` 行，不展示流式 token、工具调用中间态或完整事件；要看这些仍需运行日志/诊断。
- 注入是“模拟入站”，不证明外部平台已经连通；外部平台的真实收发、签名、回调和凭据仍需单独 smoke。
- 联调不保存自己的 UI 历史；最近 8 条来自 `run-store` 的运行日志，重启桌面后是否还在取决于日志恢复。
- 没有“清空联调回复”按钮；重新读取会话或重启 Bot 会重置面板。
- 服务器/非本机 runtime 仍是占位；当前联调只对宿主本机 runtime 有意义。
- P1–P15 改动仍在工作树，没有自动提交 Git。

## 10. P15：设置面写边界与保存反馈

### 10.1 问题

P13 的设置面复用 `BotConfig embedded`，隐藏了渠道连接区，但保存仍把打开页面时读到的旧 `connection` 一起提交。设置面打开期间渠道面若改了连接，再回设置面保存，就可能用旧账号、端口、分组覆盖新连接。另一个问题是保存成功后 `refresh()` 会换掉 `useRunStore.bots` 里的对象；设置面的 effect 以整个 `bot` 为依赖，会卸载并重读表单，导致“已写入 bots.json”的成功提示一闪就消失。

### 10.2 改动

- `bot-detail.tsx`：`embedded` 为真时，`updateBot` 只提交 `botId / name / profile / baseHash`，完全不带 `connection`；非 embedded 的详情页仍按原逻辑提交账号、端口、分组、URL、AppID、AgentID、apiBase 与三个密钥字段。嵌入式也不再校验隐藏的端口，避免脏连接值挡住 profile 保存。
- 后端 `connection` 是 `Option`：不传时 `bots_doc::update` 只改名称与 profile，并按最终平台复核现有连接；不会把连接清空，也不会补默认值。
- `bot-settings-view.tsx`：effect 依赖从整个 `bot` 改成 `botId`。同一个 Bot 因保存后刷新而换对象时，表单不再卸载重读，成功提示与未保存输入都保留；切换 Bot 仍会重读。
- 回归测试：
  - `bot-detail.test.tsx` 通过 `window.__HBOT__` 捕获 `bot.update` 载荷，断言 embedded 保存没有 `connection`，且隐藏端口为 `70000` 时仍能保存；详情页测试仍断言连接字段会提交。
  - `studio-surfaces.test.tsx` 新增“设置面只有换 Bot 才重读配置”：同 id 刷新 `bots` 数组后，`getBotProfile` 仍只调用一次。

### 10.3 验证记录

- Web：`npm run check` 通过，94 文件 / 1051 passed；`bot-detail.test.tsx` 8 passed，`studio-surfaces.test.tsx` 13 passed。
- 首屏预算未变：399,709 B / 预算 400,000 B；gzip 127,373 B / 预算 130,000 B；CSS 59,279 B / 预算 60,000 B。`bot-settings-view` 仍是懒加载的小 chunk。
- 构建：`npm run build` 与 `cargo build -p hbot-desktop -p hbot-cli -j 2` 通过；`apps/web/dist` 与 `target/debug/hbot-desktop.exe` 已更新为 P15 产物；`hbot-cli` 没有 Rust 改动，`hbot.exe` 保持原构建。
- 真实桌面（`project-desktop`，1280×800）：
  - 打开设置面，把展示名改成“验收 Bot P15”，滚到表单底部保存；
  - 等到 `refresh()` 完成后 2.5 秒，“已写入 bots.json”仍可见；
  - `bots.json` 的 `connection` 字段仍不存在（保存前也没有），证明 embedded 保存没有补写连接；
  - 验收后已从 `p15-bots-before.json` 恢复，SHA256 回到 `FA7B181D…C854`。
  - 截图：`p15-settings-saved-1280.png`（在验收临时目录）。

### 10.4 已知边界

- 本批验证的是“embedded 保存载荷不带 connection”，没有在真实桌面制造“设置面打开期间渠道面并发改连接”的竞态；P16 在 `bot-detail.test.tsx` 增加了组件级 rerender 回归，多进程并发写仍由 `botsHash` 冲突检测兜底。
- 设置面表单内部有独立滚动区，外层页面再滚动；自动化需要先滚外层 `.bd-page--project` 才能点到最底部按钮。这是现有布局，不是本批改动。
- P15 没有清理旧 Hub 的休眠 `'bots'` 分支与死链；P16 已清理，见第 11 节。
- P1–P16 改动仍在工作树，没有自动提交 Git。

## 11. P16：旧 Hub 清理、自动启动反馈与双项目切换

### 11.1 旧 Hub Bot 页物理清理

P13 只退役了可见入口，P16 把已无生产入口的休眠代码删掉：

- `features/hub/hub-pages.tsx` 删除 `HubOverview`、`HubBots`、`KpiCard`、`BotCard`、`metricValue`、`formatCpu`、`formatBytes`；保留 `EmptyProject` 转发导出、`HubLogs`、`HubPlatforms`、能力/设置/作业/文档页与 `HubPageView`。
- `HubPage` 类型删除 `'bots'`；`HubPageView` 删除对应 `case`；`app/botdeck-header.tsx` 删除 `bots: { title: 'Bot 实例' }` 映射。
- 删除只被 `HubOverview` 使用的 `overview-charts.tsx` 与 `overview-charts.test.tsx`；`hub-pages.test.tsx` 删除 `HubOverview`/`HubBots` 用例，import 收敛为 `EmptyProject, HubLogs, HubPlatforms`。
- `styles/hub-pages.css` 删除无 TS 引用的 `.bd-host-strip*`、`.bd-runtimes*`、`.bd-runtime*`、`.bd-columns*`、`.bd-bot-grid*`、`.bd-bot-card*` 与 `.bd-bot-avatar`；`.bd-kpi*` 保留，因为巡检页和工坊页还在用。
- 清理前备份：`C:\Users\MSUser\AppData\Local\Temp\hbot-hub-pages-before-p16.tsx`、`C:\Users\MSUser\AppData\Local\Temp\hbot-hub-pages-before-p16.css`。

### 11.2 自动启动反馈与连接并发回归

- `bot-detail.tsx` 增加 `autostartNote`：切换成功时显示“已开启：下次打开项目会自动启动这个 Bot。”或“已关闭：下次打开项目不会自动启动。”，以 `role="status"` 渲染；embedded 在自动启动块后，非 embedded 在连接区按钮后。
- `bot-detail.test.tsx` 的自动启动用例补开启提示断言；embedded 保存用例先渲染旧连接，再 `rerender` 为 `account: 'changed-after-open'`，模拟设置面打开期间渠道连接变化，然后保存，断言 `bot.update` 仍不带 `connection`，并保留隐藏端口 `70000` 的校验。
- 这条回归证明的是组件在“打开时读到旧连接、保存前 props 已变化”时不会提交旧连接；它不等于多进程真实竞态测试，多进程写仍由 `botsHash` 冲突检测兜底。

### 11.3 双项目切换真实桌面验收

验收环境：`project-desktop`（Bot“验收 Bot”，id `11111111-1111-4111-8111-111111111111`）与 `p12-blank`（另一个 Bot 项目），均在系统临时目录。

- 在 `project-desktop` 启动 Bot，`project_runtimes` 返回 A `pid=11696`、`alive=true`；
- 用“打开项目”切到 `p12-blank`，B 页面显示“后台运行 1 个项目”，展开后是 `project-desktop`，带“切到 / 停止”；此时 `project_runtimes` 同时返回 A 与 B 两个 alive runtime（B `pid=22908`），A 没有被切项目停掉；
- 点“切到”回到 A：状态“运行中”、已运行 47 秒、适配器“已连接 · 本地试跑通道已订阅，不连任何平台”，旧会话“布局复验继续”和上一条 mock 回复仍在；
- 验收后关闭桌面，`hbot-desktop` / `hbot` 进程均退出；`bots.json` 从 `p15-bots-before.json` 恢复，SHA256 回到 `FA7B181D19504E92F06C26FE5784AE5EA5543C55AE3CEF03385F44225762C854`。

截图（验收临时目录）：`p16-background-a-1280.png`、`p16-switched-back-a-1280.png`、`p16-autostart-on-1280.png`、`p16-autostart-off-1280.png`。

### 11.4 验证记录

- Web：`npm run check` 通过，93 文件 / 1044 passed；`hub-pages.test.tsx` 6 passed，`bot-detail.test.tsx` 8 passed，`studio-surfaces.test.tsx` 13 passed。
- 首屏：JS 388,016 B（预算 400,000 B）、gzip 124,226 B（预算 130,000 B）、CSS 59,279 B（预算 60,000 B）；entry 348,665 B，低于 350,000 B 单块上限。删掉旧 Hub 页后首屏比 P15 少 11,693 B。
- `hub-pages` 懒加载 CSS 从 33.53 kB 降到 28.96 kB（gzip 5.68 kB → 5.08 kB）。
- 构建：`npm run check` 内 `vite build` 通过；`cargo build -p hbot-desktop -p hbot-cli -j 2` 通过；`apps/web/dist` 与 `target/debug/hbot-desktop.exe` 已更新为 P16 产物。P16 没有 Rust 源码改动，未重复跑 Rust 全量测试。
- 清理后真实桌面逐个打开巡检告警、运行日志、平台接入、能力中心、角色库、宿主设置、作业看板、设计文档 8 页，全部有 `h1` 和 `.bd-page`，控制台 0 error；截图 `p16-final-start-1280.png`。
- 性能测试 `workspace-store.tabs.test.ts` 在一次全量并行运行中因阈值抖动失败（72.4 ms vs 64.5 ms），单独重跑 6 passed，随后完整 `npm run check` 93 文件 / 1044 passed；该抖动与本批改动无关。

### 11.5 已知边界

- 双项目验收证明“切项目不停 runtime、切回仍可继续用”，没有重新配置模型；验收项目没有 `agent.json`，此时新发消息会返回 `[-32002] 没有可用的模型配置`，这是运行环境状态，不是切换导致的停止。P14 的 `/count` 真实回复需要先配置模型。
- 外部平台（飞书/企业微信/QQ 等）的真实入站/出站仍未验证，需要凭据；服务器/非本机 runtime 仍是占位；`BotRuntimeView` 仍没有 `last_error` 完整事件流。
- P16 的 CSS 清理只按 TS/TSX 引用删除无主选择器，没有逐像素视觉回归；清理后重新构建，并用真实桌面打开 8 个二级页确认 0 console error，但未做逐像素对比。
- P1–P16 改动仍在工作树，没有自动提交 Git。

## 12. P17：远程 runtime、运行诊断、平台全链路与真实模型

### 12.1 P17-A 可连接的远程 runtime

之前 `ProjectSupervisor` 只会为每个项目 spawn 本地 `hbot serve --project`，无法接管已经在服务器上运行的 runtime。P17-A 增加一条**不 spawn 子进程**的连接模式：

- 契约新增 `ProjectConnectRemote { url, token }`（wire `project_connect_remote`）。它是宿主级命令，不经过项目业务 WS；`hbot-rpc` 的 `dispatch` 明确拒绝它，避免后台模式误以为能远程连接自己。
- `project_runtime.rs`：
  - `ProjectRuntimeInfo.remote_url` 暴露连接地址；远程 runtime 的 `pid=0`、`addr=0.0.0.0:0`、`stop_file=None`，不参与本机 CPU/内存采样。
  - `ProjectSupervisor::connect_remote(url, token)` 把地址规范成 `ws(s)://`，复用同 URL 的活连接；连接键是 `PathBuf::from("remote://<url>")`。
  - `WsClient::connect_url` 支持任意 `ws://` / `wss://`；`wss` 由 `tokio-tungstenite` + rustls 校验证书。读任务或写任务任一结束都会标记 `closed`，所有在飞请求立刻失败，不会让 UI 挂死。
  - 远程 `shutdown` 只断开本端，不写对端停止文件；`stop_project` 对 `remote://` 跳过 `canonicalize`。
- `DesktopHost`：
  - `dispatch_on` 的 `ProjectConnectRemote` 分支连接并切 active；普通命令在 active 是 `remote://` 时只查现有连接并转发，连接断了明确回 `-32006`，**不会偷偷在本地另起一个 runner**。
  - `ProjectOpen { path: "remote://…" }` 只切 active，不 spawn；P23 起若进程内没有活连接，会先用加密保存的 URL/token 自动重连一次，失败再让用户重填；`project_reveal` 对远程明确拒绝“没有本机项目文件夹可打开”。
- 前端：
  - 命令面板新增「连接远程 runtime…」；项目对话框新增 `remote` 模式，只收 `ws(s)://` 地址与 token，不显示本地路径/名称/模板，也不把 token 写进 `hbot.json`。
  - `project_runtimes` 类型补 `remote_url`；启动页的「运行位置」对远程显示 `远程` 与真实 `ws(s)://` 地址，不再误写“本机 runtime”；后台项目行对远程显示「断开」并说明只断本端。
  - `project.open` 的 `remote://` 分支让“切到”已连接的远程项目只切 active。
- 验证：
  - `cargo test -p hbot-desktop --lib remote` 2 passed：`remote_urls_are_normalized_to_ws` 覆盖 `http(s)→ws(s)`、拒绝 `ftp`/空/缺主机；`connects_a_remote_runtime_and_forwards_commands` 真起 `hbot serve --bind 127.0.0.1:0 --project … --token …`，经 `ProjectConnectRemote` 连接后转发 `bot_list`，断言 `remote_url`、`pid=0`、切回不重连，断开后再发命令回 `-32002`，且不会 spawn 本地进程。
  - 真实桌面：启动本地 `hbot serve --bind 127.0.0.1:8790 --project p12-blank --token p17-remote-token`，在桌面命令面板连接 `ws://127.0.0.1:8790/ws`；`project_runtimes` 同时返回本地 `pid=4804` 与远程 `pid=0 / remote_url=ws://127.0.0.1:8790/ws`，两者都 alive；切到远程后当前 Bot 变成 `p12-blank` 的 Bot，展开后台项目可切回 `project-desktop`，切回后仍显示“运行中”，本地 runtime 未被停掉。截图：`p17-remote-connected-1280.png`、`p17-remote-switched-back-1280.png`。

已知边界（P17 初始状态）：当时远程 token 只用于本次连接，不落盘，桌面重启后需要重新连接，断线也不会自动重连。P21 已补会话内断线自动重连，P23 已补加密凭据持久化与重启后 saved 行/自动重连；当前仍要求用户显式「断开 / 忘记」才会删除凭据。服务端仍只监听明文 TCP，公网必须由反向代理终结 TLS 后使用 `wss://`，且非回环绑定需要 `--allow-remote` 显式确认。

### 12.2 P17-B 完整运行诊断事件流

原 `BotRuntimeView` 没有错误字段，启动页“最近错误”只读 `runStore.error`，崩溃收尾只写日志；Bot 停止后诊断也随 runtime 一起消失。P17-B 把它补成可回看的运行现场：

- 契约 `BotRuntimeView` 增加 `last_error`、`last_error_at`、`recent_events`；`BotRuntimeEventView { kind, at, message }` 为开放 kind 字符串。TS 生成后 `lastError/lastErrorAt` 可空，`recentEvents` 为必填数组。
- `BotRegistry` 增加独立于运行表的 `diagnostics: Mutex<HashMap<BotId, BotDiagnostics>>`，环形上限 20 条；`record_diagnostic`、`record_diagnostic_error`、`diagnostics`、`clear_last_error` 四个入口。
- 记录点：启动成功 `started`、启动失败 `start_failed`、读循环意外结束 `adapter_error`、崩溃收尾 `crash`、正常停止 `stopped`；模型路由缺失/provider 初始化失败/调用失败/60 秒超时/空回复/正则改写为空统一记 `model_error`。模型成功回复后清 `last_error`，但事件历史保留。
- 前端：`bot-diagnostics.ts` 优先用 `runtime.lastError`，复制文本带最近 8 条事件；启动页右侧新增「最近运行事件」卡（显示最后错误 + 最近 6 条）；Bot 详情页在「启动步骤」前新增「运行诊断」卡。
- `runStore`：`bot.status = stopped` 时若该 runtime 仍有 `lastError` 或 `recentEvents`，保留诊断快照并把运行指标清 `null`；`start()` 失败后补 `loadRuntimes()`，启动失败能立即拉到诊断。
- 验证：
  - `cargo test -p hbot-rpc --lib app::bots::tests` 2 passed（错误保留/环形截断、停止后仍可读）。
  - 真实桌面：先配置项目 `agent.json` 发一条真实模型消息（成功），临时移走 `agent.json` 再发一条，界面出现 `[-32002] 没有可用的模型配置…`；启动页「最近运行事件」显示 `model_error` 与具体原因，事件流同时保留 `started`。恢复 `agent.json` 后再发，模型回“恢复成功”，`last_error` 清除，历史事件仍可见。截图：`p17-diagnostic-model-error-1280.png`、`p17-model-recovered-1280.png`。

已知边界（P17 时点）：诊断环只保留宿主当前进程内的最近 20 条，不落库；更久历史走 `logs_tail`。P19 已补落盘，见 §14.1；诊断卡依赖 `bot_runtime` 轮询/事件刷新，不是独立推送通道。

### 12.3 P17-C 外部平台全链路与真实凭据入口

平台适配器代码与协议层测试此前已有：OneBot 11、QQ 官方、local、webhook、Telegram、飞书、企业微信、钉钉、Discord；`crates/hbot-adapters/tests/platforms_http.rs` 的 17 个 loopback 用例覆盖签名、AES、challenge、长轮询、附件上传与出站 POST。

本轮补的是**适配器入站 → supervisor → QuickJS `onMessage` → `ctx.reply` → outbound → 适配器真实出站 HTTP** 的全链路，不只测协议函数：

- 新增 `crates/hbot-rpc/tests/webhook_platform_e2e.rs`：
  - `webhook_platform_inbound_reaches_bot_and_reply_posts_back`：真 `bots.json(platform=webhook, port=0, token, url=callback)`，`bot_start` 启动真 Webhook 监听，轮询 `adapter_list` 解析实际端口；发带 `X-HBot-Timestamp` + `X-HBot-Signature` 的 POST；JS handler 返回 `pong:收到请回复`；本地 callback server 真收到出站 JSON，断言文本与会话 id。
  - `telegram_platform_polls_an_external_update_and_posts_the_reply`：假 Telegram Bot API（`apiBase` 指向 loopback），第一次 `getUpdates` 回真实形状的 update（chat 1001、message 11、text “telegram 外部消息”），后续空轮询；`bot_start` 后真实 `sendMessage` POST 到假 API；JS handler 回 `pong:telegram 外部消息`，断言 `reply_to_message_id = 11`。
- 修掉两个真实平台 bug：
  1. `hbot-adapters/src/platforms/telegram/mod.rs` 的 `normalize_update` 原先没有设置 `platform_message_id`，只把 `external_id` 设为 `tg-<chat>-<message>`；修复后 `event.platform_message_id = Some(message_id)`。
  2. `hbot-rpc/src/app/runtime/sandbox_handler/util.rs` 的 `passive_reply_id` 原先直接拿 `ctx.external_id()` 当 `reply_to`，Telegram 会收到 `tg-1001-11` 并因不是数字拒绝 `sendMessage`；现在优先读归一化层 payload 的数字 `messageId`，OneBot 数值相同，QQ 官方 `messageId=None` 时回退 `external_id`。
- 验证：`cargo test -p hbot-rpc --test webhook_platform_e2e -- --nocapture` 2 passed；`cargo test -p hbot-adapters --test platforms_http` 14 passed。

真实外部平台边界：当前机器没有 `TELEGRAM_BOT_TOKEN`、飞书、企业微信、钉钉、Discord、QQ 等真实凭据（仓库只有 `.env.example`，无 `.env`）；`crates/hbot-adapters/tests/platforms_real.rs` 默认 `#[ignore]`，缺环境变量时只打印缺哪个变量并跳过，不回显密钥。因此本轮**不能声称**真实飞书/企微/钉钉/QQ/Discord 收发已验收；已有的是真实 loopback HTTP/WS 全链路 + 真实协议行为，不是公网平台凭据验收。

### 12.4 P17-D 真实模型联调

本机存在模型网关 `http://127.0.0.1:3425/v1`（OpenAI 兼容，密钥 `magpie` 为网关本地占位值），验收项目补 `.hbot/agent.json`：

```json
{ "baseUrl": "http://127.0.0.1:3425/v1", "apiKey": "magpie", "model": "auto/deepseek-v4.1-flash" }
```

- 先直接 `POST /v1/chat/completions` 验证网关可用，返回“模型可用”（18 prompt / 2 completion tokens）。
- 真实桌面：启动 `project-desktop` 的 Bot，在启动页试聊输入“用一句话介绍你自己，并说明你是一个测试 Bot。”；`src/main.ts` 走 `ctx.ai.complete`，回复“桌面验收初始，正在配合布局复验——我是个测试 Bot。”，界面显示 `auto/deepseek-v4.1-flash · 输入 313 / 输出 14 tokens`，不是 mock。
- 再移走 `agent.json` 发消息触发真实模型配置错误，恢复后再发“只回复‘恢复成功’四个字”，回复“恢复成功”（347 输入 / 2 输出 tokens），证明失败与恢复都走真实网关/真实路由，不是写死。
- 验收后 `agent.json` 已恢复为测试前状态（原项目没有此文件，因此删除测试文件；如果用户后续要保留模型配置，可重新写这份 JSON）。`bots.json` 仍保持 `FA7B181D…C854`。

已知边界：本次只验证了 OpenAI 兼容的本地网关与 `auto/deepseek-v4.1-flash`，没有验证真实公网供应商、流式输出、工具调用与多模型切换；模型测试使用本地回环网关，不依赖外网。

### 12.5 P17 验证汇总与边界

- Web：`npm run check` 通过；93 文件 / 1048 passed；`bot-home.test.tsx` 12、`project-dialog.test.tsx` 11、`command-registry.test.ts` 10、`ipc-mock.test.ts` 18。
- 首屏：JS 389,981 B（预算 400,000 B）、gzip 124,825 B（预算 130,000 B）、CSS 59,279 B（预算 60,000 B）；entry 349,496 B，低于 350,000 B。
- Rust：`cargo fmt --all -- --check` 通过；`cargo check --workspace --all-targets -j 2` 通过；`cargo clippy -p hbot-contract -p hbot-rpc -p hbot-desktop -p hbot-adapters -p hbot-cli --tests -- -D warnings` 通过；`cargo test -p hbot-contract -p hbot-rpc -p hbot-desktop -p hbot-adapters -p hbot-cli --tests -j 2 -- --test-threads=1` 共 69 个测试目标 / 1145 passed / 9 ignored / 0 failed；`cargo run -q -p xtask -- gen --check` 149 个生成文件 + 3 个示例 `hbot.d.ts` 一致；其中 P17 定向 `cargo test -p hbot-desktop --lib remote` 2 passed、`cargo test -p hbot-rpc --lib app::bots::tests` 2 passed、`cargo test -p hbot-rpc --test webhook_platform_e2e` 2 passed、`cargo test -p hbot-adapters --test platforms_http` 14 passed。
- 说明：并行跑 `bot_conversations` 时曾遇到一次 `projects.path` 唯一约束失败（同一测试进程的夹具共享状态）；该用例单跑与串行重跑均 6/6 通过，属于测试夹具并发敏感，不是 P17 代码回归。全 workspace 的 `hearth-e2e` 验收测试包含 release 构建，未在本轮长时间等待，改用受影响 crate 的完整测试与定向 E2E 收口。
- 构建：`cargo build -p hbot-desktop -p hbot-cli -j 2` 通过；`apps/web/dist` 与 `target/debug/hbot-desktop.exe` 已更新为 P17 产物。
- P1–P17 已在本地 `master` 提交 `2842fad`（没有 push）；P18–P22 改动仍在工作树，没有自动提交 Git；验收项目的 `bots.json` 未改变，模型配置已恢复测试前状态。

## 13. P18：角色扮演对话里的工具调用

### 13.1 范围

P18 只给 `bot_chat` 的角色扮演试聊加工具，不给平台消息链路、不给 Agent 会话，也不把 Agent 的文件/命令/HTTP 工具借过来。角色扮演能用的工具是一份固定白名单：

- `roleplay_recall_memory`：按关键词召回这个 Bot 的长期记忆。
- `roleplay_save_memory`：写入一条长期记忆；重复正文更新原记录。
- `roleplay_get_variable`：读 `chat` / `global` 变量。
- `roleplay_set_variable`：写 `chat` / `global` 变量。

这四个工具只读写当前 Bot 的 `.hbot/roleplay/<bot>/memory.json` 与 `.hbot/roleplay/<bot>.vars.json`，没有文件系统、命令、网络或跨 Bot 能力。

### 13.2 启用与策略

`BotProfileConfig.tools` 是启用清单：为空 = 不启用任何角色扮演工具；写进清单的角色扮演工具才生成 `ToolSpec`。`permissions.allow` 为空表示不额外限制，`deny` 优先于 `allow`。未知工具名（例如 Agent 的 `read_file`）不会进入角色扮演请求。

设置面的「工具」输入框下补了一行说明，列出四个名字；仍然由用户显式写入才会启用。这样默认不改变现有 Bot 的行为。

### 13.3 工具循环

`bot_chat` 原来只发一次 `provider.complete`，现在：

- 第一次请求带过滤后的 `tools`；模型返回 `tool_calls` 时，把助手消息原样追加，再逐个执行工具，把结果作为 `ChatMessage::Tool` 回填，继续请求。
- 最多 4 个模型回合、8 个工具调用；超出直接失败，不无限循环。
- 单个工具失败（参数缺失、未知作用域等）作为工具结果回填给模型，让模型有机会改参数，而不是整轮对话立刻断掉。
- 整个循环共享原来的 60 秒超时；超时会取消 provider 请求。最终用量是各步 `prompt_tokens` / `completion_tokens` 的累计值。
- 工具执行后如果模型在下一步失败，已经写入的记忆/变量仍会落盘；`memory_dirty` / `variables_dirty` 分别触发 `save_memory` / `save_variables`。
- `BotChatContextView.messages` 会包含工具结果消息，调试时能看到完整的请求上下文。

### 13.4 验证与边界

- 单元测试：`roleplay_tools_are_opt_in_and_respect_allow_deny` 覆盖空清单、未知工具、allow、deny；`runtime_tool_mutations_are_marked_and_persisted` 覆盖记忆写入/召回、变量读写、非法作用域与落盘；`tool_results_are_visible_in_the_context_snapshot` 覆盖上下文里的 `tool` 角色。
- 真实模型联调：隔离项目 `.hbot/agent.json` 指向本机 `http://127.0.0.1:3425/v1`（`auto/deepseek-v4.1-flash`），`hbot serve` 起真实 RPC，WS 发送一条要求“先 `roleplay_save_memory` 记住、再 `roleplay_set_variable` 设置 `chat.hp=7`、最后只回复工具完成”的 `bot_chat`。模型确实发起两次工具调用，回填后最终回复“工具完成”；响应 `promptTokens=3453`、`completionTokens=125`，上下文里能看到 assistant 空文本 + 两条 `tool` 结果，`context.variables` 显示 `chat.hp=7`。落盘复查：`memory.json` 出现“P18 工具调用成功”，`vars.json` 为 `{"chat":{"hp":7},"global":{}}`。另发一条要求 `roleplay_recall_memory` 查询 `P18` 的请求，模型返回“命中的只有一条，正文原样如下：「P18 工具调用成功」”。
- 已知边界：角色扮演工具没有审批 UI；能做的是记忆/变量这类项目内状态，不是外部副作用。平台消息链路是否要工具、要不要审批、如何限制出站，仍是后续设计问题。P26 只补了每轮快照，不改变这条审批边界。


## 14. P19–P25：诊断落盘、素材流转、远程凭据与全量收口

### 14.1 P19 运行诊断落盘

诊断环原来只在宿主内存里，重启 `hbot serve` 或切换项目后“最近运行事件 / last_error”会消失。P19 把它落到项目自己的 `.hbot/bot_diagnostics.json`：

- 文件形状 `{"version":1,"bots":{"<botId>":{"lastError":...,"lastErrorAt":...,"events":[...]}}}`，每个 Bot 仍只保留最近 20 条事件。
- `BotRegistry::attach_persistence` 在打开项目、旧 runtime 停止且 workspace 切换完成后挂接新路径；切项目从文件重新加载，A 项目的同一 BotId 诊断不会带到 B 项目。
- 文件不存在、读失败或 JSON 损坏都从空诊断开始并记 `warn`；坏文件不会被一次读操作覆盖，后续真实事件会重写。
- 写入用同目录 `.json.tmp` + `fsync` + `rename`；Windows 上对 `PermissionDenied` / `WouldBlock` 做 5 次 40ms 重试。写失败只 `warn`，不影响 Bot 启停或聊天结果。

真实进程验收（2026-11-30）：临时项目 `%TEMP%\hbot-p19-diag` 用当前 `target\debug\hbot.exe serve --bind 127.0.0.1:8792` 启动，`bot_start` 因缺 `src/` 触发 `start_failed`，再 `bot_stop` 记录 `stopped`；`.hbot/bot_diagnostics.json` 出现 3 条事件和 `lastError`。写停止文件让服务优雅退出，再用同一项目重启服务，`bot_runtime` 读回同一条 `lastError` 与 3 条事件，证明不是内存残留。

### 14.2 P20 角色卡 / 世界书导入导出

P20 新增 `bot_roleplay_import` / `bot_roleplay_export` 两条命令，驾驶舱的角色卡页、世界书页和未激活空态都有折叠面板。导入复制到 `cards/` / `worldbooks/` 的唯一文件名，再合并配置；导出角色卡按当前 `runtime.source` 原样复制，世界书优先外挂文件、其次角色卡内嵌 `character_book`。P24 又补了本地桌面的系统文件选择器：导入先落到 `imports/`、导出先写 `exports/.staging/` 再「另存为」；P25 让 PNG 卡的 `chara` / `ccv3` 原始 JSON 也能导出内嵌世界书，未知字段原样保留。详细规则见 `docs/20-roleplay.md` §10.1。

真实桌面验收（2026-11-30）：`target/debug/hbot-desktop.exe` 经 WebView2 CDP 打开 `%TEMP%\hbot-p20-ui`，角色卡导入 `imports/hero.json` → `cards/验收角色.json`（964 B），导出 `exports/hero-export.json` 成功；重复导出不勾覆盖返回 `-32003 conflict`，勾选覆盖后成功。世界书导入 `imports/lore.json` → `worldbooks/lore.json`（618 B），配置出现 `world`；导出 `exports/lore-export.json` 成功。磁盘文件与配置逐项核对。

### 14.3 P21–P23 远程 runtime 自动重连与凭据持久化

P21 在远程 `ProjectRuntime` 内保存 URL 与 token，新增 `reconnect_remote`：普通命令发现连接已关闭时，先按同一连接键自动重连一次；`project_open` 切回已断开的远程项目也走同一路径。用户显式 `stop_project` 会移除连接，之后不再自动重连。建连加 10 秒上限，避免服务端不可达时命令一直挂着。

P23 把凭据落盘到 `<data_dir>/remote-credentials.json`，只保存成功连接过的 `ws(s)://` URL 与 token；Windows 用当前用户 DPAPI 加密（密文前缀 `dpapi:v1:`），加密失败不降级明文。`ProjectRuntimeInfo` 新增 `saved`，启动时把“已保存但当前无活连接”的远程项显示为 `pid=0 / alive=false / last_error=已保存远程连接；打开时自动重连 / saved=true`；`reconnect_remote` 在进程内没有连接时从加密文件回退；显式 `stop_project` 删除凭据。文件用同目录 `.tmp` + rename，坏文件只 `warn`，读失败不会覆盖原文件。

真实 loopback 回归 `connects_a_remote_runtime_and_forwards_commands` 扩展为：连接 → `bot_list` → 强杀服务端 → 同端口重启 → 新 `DesktopHost` 只凭同一 data_dir 看到 saved 行 → `project_open(remote://…)` 自动重连 → `bot_list` 成功 → 显式停止后凭据被忘记。1 passed。

真实桌面验收（2026-11-30）：命令面板连接 `ws://127.0.0.1:9334/ws` 后重启桌面，启动页「项目连接」显示 `0 个运行中 · 1 个已保存`、`已保存远程连接` 和「凭据已加密保存；点「连接」自动重连」；点「连接」自动重连并切到远程项目；切回本地后点「断开」，面板行消失，`remote-credentials.json` 变为 `{"version":1,"connections":[]}`。截图 `%TEMP%\p23-saved-row.png`、`%TEMP%\p23-reconnected.png`。

### 14.4 P22 全量闸门与边界

- Rust 全量：`cargo test --workspace --tests -j 2 -- --test-threads=1`，**130 个测试目标 / 2477 passed / 23 ignored / 0 failed**。
- 定向：P19 `cargo test -p hbot-rpc --lib bots::tests` 23 passed；P20 `cargo test -p hbot-rpc --lib roleplay::tests` 36 passed；P21 `connects_a_remote_runtime_and_forwards_commands` 1 passed。
- `cargo fmt --all -- --check` 通过；`cargo clippy -p hbot-contract -p hbot-rpc -p hbot-desktop -p hbot-workspace --all-targets -- -D warnings` 通过。
- Web：`npm run check`（类型、IPC 检查、Vitest、构建、预算）通过，**93 个文件 / 1048 passed**；首屏 JS 390212 B / gzip 124873 B / CSS 59279 B。
- 生成物：`cargo run -q -p xtask -- gen --check`，**151 个生成文件 + 3 个示例 `hbot.d.ts` 一致**。
- 构建：`cargo build -p hbot-desktop -p hbot-cli -j 2` 通过。
- 真实平台凭据在 P22 时点仍未接入：飞书 / 企微 / 钉钉 / QQ / Discord 的真实账号收发不能声称已验收；已有的是 loopback / 协议 / webhook 测试。QQ 的真实账号收发后由 P26 单独补齐，见 §15；其余平台仍未验收。
- 诊断在 P22 时点只保留每 Bot 最近 20 条，没有持久化查询或推送；P19 已补落盘，见 §14.1。导入导出当时只接受项目内相对路径、没有系统文件选择器，PNG 卡内嵌世界书也不能单独导出为 JSON；后两项已由 P24 / P25 补齐，见 §14.5。

### 14.5 P24 / P25 系统文件选择器与 PNG 内嵌世界书导出

P24 在桌面宿主内注册 `roleplay_pick_import` / `roleplay_save_export` 两条 Tauri 命令。`tauri-plugin-dialog` 只由 Rust 侧调用，不把 dialog 权限暴露给 WebView：

- 导入：原生选文件 → 校验 32 MiB 上限与扩展名（card=`json|png`，world=`json`）→ 复制到 `<project>/imports/import-<uuid12>.<ext>` → 返回项目内相对路径；真正的 `bot_roleplay_import` 仍由 runtime 解析并写配置。
- 导出：前端先 `bot_roleplay_export` 写到 `exports/.staging/export-<stamp>.<ext>`，再打开系统「另存为」。宿主只允许源路径位于项目 `exports/`，canonicalize 后必须仍在项目内；复制成功后清理 staging，取消也清理。保存对话框默认目录是项目 `exports/`，避免 Windows 落到不可写的 `C:\Users\Default\Documents`。
- 两条命令都是 `async fn`，用 `tokio::sync::oneshot` + `pick_file` / `save_file` 回调等用户选择。最初用同步 `blocking_save_file()` 会把主线程消息循环和保存对话框互相卡死，实机表现为永远停在「另存中…」；改成异步回调后取消/保存都能返回。
- 远程 `remote://` 项目禁用本机选择器，只保留服务器内相对路径输入；手动路径输入仍作为高级/远程入口。

P25 在 `hbot-roleplay::card` 增加 `read_card_value`：JSON 直接解析，PNG 复用 `chara` / `ccv3` 候选块扫描并解 base64，返回未丢字段的原始 JSON。`bot_roleplay_export(kind=world)` 对 PNG 不再报错，而是从原始值取 `data.character_book` / `character_book` 导出，未知字段原样保留，且不回写 PNG。单测 `reads_png_raw_value_without_dropping_book_fields`、`exports_a_png_embedded_worldbook_to_json_without_losing_unknown_fields` 均通过。

真实桌面验收（2026-11-30）：项目 `hbot-p24-ui` 通过「从电脑选择…」导入外部 `PNG角色.png`（948 B）→ `imports/import-368930717eb4.png` → `cards/png验收角色.png`，配置 `character` 指向该卡，驾驶舱识别出 PNG 内嵌世界书；世界书页点「另存为…」，保存对话框默认目录为项目 `exports/`，保存得到 `exports/lore.json`（675 B），staging 清理完毕；JSON 中 `extensions.keep = "unknown"` 保留。截图 `%TEMP%\p24-imported.png`、`%TEMP%\p24-native-dialog.png`。

### 14.6 P23–P25 全量闸门（2026-12-01）

- Rust：`cargo test --workspace --all-targets -j 2` = **137 个测试目标 / 2485 passed / 23 ignored / 0 failed**。
- 定向：`cargo test -p hbot-roleplay --lib card::tests` 8 passed；`cargo test -p hbot-rpc --lib roleplay::tests` 37 passed；`cargo test -p hbot-desktop --lib` 60 passed / 1 ignored。
- 工程：`cargo fmt --all -- --check` 通过；`cargo clippy --workspace --all-targets -j 2 -- -D warnings` 通过；`cargo run -q -p xtask -- gen --check` = 151 个生成文件 + 3 个示例 `hbot.d.ts` 一致；`cargo build -p hbot-desktop -p hbot-cli -j 2` 通过。
- Web：`npm run check` = 93 个测试文件 / 1048 passed；首屏 JS 390212 B（预算 400000）、gzip 124887 B（预算 130000）、CSS 59279 B（预算 60000），全部通过。
- 截至 P23–P25，真实平台凭据仍未提供：飞书 / 企微 / 钉钉 / QQ / Discord 的真实账号收发不能声称已验收；已有的是 loopback / 协议 / webhook 测试，适配器按用户要求放到最后。QQ 的真实账号收发后由 P26 单独补齐，见 §15。

## 15. P26：真实渠道账本、QQ 实机与逐轮快照

### 15.1 渠道会话不再从 `[reply]` 日志猜

启动页原来的“运行时联调”只读运行日志里的 `[reply]` 行，非 `local` 平台可能一条也看不到，也无法证明消息真的进出过平台。P26 新增只读命令 `bot_history`：

- 契约：`BotHistory { botId, conversationId, limit }`，wire 为 `bot_history`；返回 `BotHistoryMessage[]`，字段是 `direction` / `messageId` / `text` / `senderId` / `at` / `state`。
- `direction` 只有 `inbound` / `outbound`；`outbound` 行带 `state`：`pending` 只代表**已入队**，`sent` 才是平台接受了这次发送，`failed` 是重试耗尽；入站行 `state` 恒为空串。聚合计数仍看 `bot_runtime.outboxSent` / `outboxFailed`。
- 顺序是时间升序，同一毫秒按 `messageId` 稳定排序；`limit` 上限 200，0 返回空数组。
- handler 先校验 Bot、会话存在且 `conversation.bot_id` 属于该 Bot；ID 写错返回 `-32001 not_found`，不把别的 Bot 的聊天记录借出来。
- 存储层复用 `Store::list_history`，把 `inbound.payload_json` 的顶层 `text` 与 `outbound.text` 合成一张账本，不改写、不重发。

Web 端“本地试聊”旁边的页签从“运行时联调”改名为“渠道会话”：打开后读 `bot_conversations`，选中会话后每 2 秒轮询 `bot_history` + `bot.runtime`，按时间显示“收到 / 出站”、时间、平台发送者 ID、正文和逐条送达状态（待发送 / 已发送 / 发送失败）；出站聚合计数单独显示“已发送 / 失败 / 重试 / 队列”。`local` 平台保留 `bot_inject` 输入框；QQ 等被动回复平台明确提示“面板注入没有平台 msg_id，会被适配器拒绝，请直接在平台里发消息”。

### 15.2 QQ 官方机器人真实账号验收（2026-12-01）

项目：`projects/qq-chat`；Bot：`2256c2c4-99ee-43b0-a41b-e30a2eafd79c`（`QQ 聊天助手`）；会话：`a2a5e8ac-59b5-85bb-9a51-1cc4798b5edb`（`private`，externalId `336390D2FCA8472A739B0B1B2B6A3A90`）。

- 用当前 `target\debug\hbot.exe serve --project projects\qq-chat --bind 127.0.0.1:8799` 启动真实 runtime；`adapter_list` 返回 `connected=true`、`connectLatencyMs=262`、`detail=被动回复端口就绪，网关由客户端监督重连`。
- 模型网关 `127.0.0.1:3425` 可用，真实模型回复能进入 outbox；清掉两条面板注入测试数据后，`bot_history` 读回该会话 **30 条**真实 `inbound` / `outbound`，包括 `/help`、`/ping`、`你是谁` 等历史和对应回复。
- 用带 `senderId` 读取回填的新二进制重启后，同一会话仍读回 **30 条**；15 条入站的 `sender_id` **列全为空**，但 `bot_history` 15 条都返回了平台 openid。这是读取回填在真实 QQ 库上的证据，不是插库，也不是等新消息。
- 这 30 条是“平台入站 → 去重落库 → 模型/命令 → outbox → 被动回复”的历史证据，不是 loopback、不是 mock、不是日志投影。
- 同时确认 `bot_inject` 不能用于 QQ：注入事件没有平台 `msg_id`，QQ 适配器拒绝被动回复。两条注入入站和对应两条 `pending` 出站已在测试后删除；改动前的数据库备份是 `.hbot/hbot.db.20261201-p26-before-clean`（连同当时的 `-wal` / `-shm`）。

### 15.3 平台发送者 ID 落库

P26 修了入站去重链路的一个真实缺口：`Inbox::admit` 原来调用 `insert_inbound_if_new`，把 `NormalizedInbound.sender_id` 丢在内存里，库里永远是空串。现在改调 `insert_inbound_with_sender`，新入站的平台发送者 ID 会落进 `inbound.sender_id`，渠道会话才能显示“谁说的”。

旧行不**改写**库，但读取时回填：`inbound.payload_json` 从第一天就带顶层 `senderId`，`Store::list_history` 在该列是空串时从 payload 取同一个值，列里有值则以列为准。这样 P26 之前的 QQ 私聊历史不必等新消息就能显示平台 openid，也不伪造任何占位值。新增测试 `inbound_sender_id_falls_back_to_payload_only_when_the_column_is_empty` 同时断言“旧行回填、新行列值优先、非字符串不猜”。

2026-12-01 在 `projects/qq-chat` 的真实库上复验：15 条历史入站的 `sender_id` 列全为空，`payload_json.senderId` 15 条全有值；重启新二进制后 `bot_history` 的 15 条入站全部返回平台 openid，出站仍逐条 `state=sent`。**新入站的列落库**没有在这次复验里产生新消息，所以仍只算代码与集成测试覆盖，等用户在 QQ 里再发一条后复核。

QQ 官方只下发 `user_openid` / `group_openid`，**不是 QQ 号**；私聊会话的 `externalId` 与入站 `senderId` 是同一个 openid，群聊里 `externalId` 是群 openid、每条入站的 `senderId` 才是具体成员。Web 端把私聊明确标成“玩家 openid”，不再把群 ID 和玩家 ID 混成一个“发送者”。

### 15.4 角色扮演记忆/变量逐轮快照

`bot_chat` 在角色扮演模式下，每轮请求前给 `.hbot/roleplay/<bot>/memory.json` 与 `.hbot/roleplay/<bot>.vars.json` 各留一份快照，目录在 `.hbot/backups/roleplay/<bot>/<timestamp>-<rand>/`，清单 `section` 为 `turn`。

- 快照发生在变量宏编译和工具执行之前，恢复拿到的是“这轮开始前”的状态；不会把半轮工具结果当成上一轮。
- 手工编辑快照仍保留 20 份；逐轮快照单独保留 20 份，聊天多了不会把手工保存前的证据挤掉。
- 快照失败只记 `warn`，不阻断聊天；恢复仍要求 Bot 停止，并会先给当前文件再留一份快照。

新增测试 `turn_snapshot_keeps_pre_turn_memory_and_variables` 断言 `turn` 快照包含两份文件，且 `list_backups` 能读回。

### 15.5 诊断持久化的口径校正

P19 已把诊断环落到 `.hbot/bot_diagnostics.json`，重启 `hbot serve` 和切项目都能读回。P26 只校正文档里“诊断不落库”的旧口径，不改诊断实现；当前每个 Bot 仍只保留最近 20 条事件，更久历史走 `logs_tail`，也没有独立推送通道。

### 15.6 P26 / P27 全量闸门（2026-12-01）

- Rust：`cargo test --workspace --all-targets -j 1 --no-fail-fast` = **137 个测试目标 / 2492 passed / 23 ignored / 0 failed**。并行 `-j 2` 时 `hbot-command` 的 CPU 用量断言会因 Windows 采样抖动误报（实测 78 ms）；断言已改为只要求非零 `>= 20 ms`，单跑与单 worker 全量都通过。
- 工程：`cargo fmt --all -- --check` 通过；`cargo clippy -p hbot-adapters -p hbot-cli -p hbot-store -p hbot-bot -p hbot-rpc -p hbot-contract --all-targets -- -D warnings` 通过；`cargo run -q -p xtask -- gen --check` = 152 个生成文件 + 3 个示例 `hbot.d.ts` 一致；`cargo build -p hbot-desktop -p hbot-cli -j 2` 通过。
- Web：`npm run check` = 93 个测试文件 / 1051 passed；首屏 JS 390212 B（预算 400000）、gzip 124885 B（预算 130000）、CSS 59279 B（预算 60000），全部通过。
- QQ 现场：真实 runtime `adapter_list.connected=true`，`bot_history` 读回 30 条历史，15 条入站的 `senderId` 全部由 payload 回填，出站逐条 `state=sent`；`bot_inject` 在 QQ 上被适配器拒绝，测试注入行已清理，备份见 §15.2。
- P27 增量：CLI 平台名单用例 +1、Web 渠道会话用例 +2；Rust 2492、Web 1051 即本轮新总数。三个非 QQ 适配器的 runtime 验收证据见 §16。

### 15.7 仍未并入本轮代码的边界

- **工具审批 UI**：P18 的四个角色扮演工具只写当前 Bot 的项目内记忆/变量，没有文件、命令、网络或跨 Bot 副作用；这轮没有把审批做成“点一次确认”的空壳。等平台消息链路真的接外部工具时，再按副作用分级接审批网关。
- **远程 runtime 原生 TLS**：服务端仍是明文 TCP，公网继续要求反向代理终结 TLS 后使用 `wss://`；非回环绑定仍需 `--allow-remote`。自签证书不等于安全，也会把 WebView 证书校验带进运行时，没在这轮硬塞。
- **其它平台真实凭据**：飞书 / 企微 / 钉钉 / Discord / Telegram 仍没有可复用真实账号；P27 已把 webhook / telegram / feishu 跑通到“真 runtime + 本机协议服务”，但这不等于公网真实账号验收，`platforms_real.rs` 的 6 个真实凭据用例仍 `ignored`。

### 15.8 “后台看玩家聊天”的边界

当前能看的是**发给这个 Bot 的消息**，不是平台上的任意私聊：

- 数据源只有 `inbound` / `outbound` 两张账本，按 `bot_id + conversation_id` 读；私聊不一定只有一位玩家、`externalId` 也不一定是玩家 ID（QQ 私聊的 `externalId` 是 user_openid，飞书 p2p 的 `externalId` 是 chat_id，玩家是入站 `senderId` 的 open_id）。所以 UI 从入站行归纳参与者：单人显示“玩家 <id>”，多人显示“发送者 N 人”，会话标题只显示会话本身。
- 启动台 →“渠道会话”是单机操作员视图：选会话、看收发正文、发送者 openid、出站逐条 `state`。它不是平台级客服后台，没有跨 Bot 玩家档案、没有跨会话搜索/导出。
- 原始事件 `raw` 会随 `payload_json` 落库便于排查，里面可能有昵称、头像、消息场景 token；当前 UI 只展示 senderId 和正文，不展示昵称/头像。`.hbot/hbot.db` 是操作员自己的数据文件，不应随意发给第三方。
- 还没有做：告知/同意、用户 ID 采集开关、保留期限与自动删除、脱敏、权限分级、操作审计。要做成多人运营后台，必须先补这些，再谈跨玩家检索；否则“能记录”会变成没有边界的长期留存。

## 16. P27：非 QQ 适配器的真实 runtime 验收

### 16.1 验收口径

没有公网真实账号，不等于只能测 `normalize`。P27 用“本机假平台服务 + 真 `hbot serve` + 真 Store + 真 QuickJS handler”跑完整链路：平台协议由本机 HTTP 服务模拟，入站走真实适配器解析、去重、账本落库和用户 handler，出站走真实发送路径并回写 `state`。

这条链能证明 runtime 装配、平台协议、账本和回复目标都对；不能证明公网真实账号已接通。对外只能表述为“真实 runtime 链路 + 本机协议服务”。

### 16.2 三条链路

| 平台 | 入站入口 | 出站断言 | 账本 |
| --- | --- | --- | --- |
| `webhook` | `POST /webhook/<bot>`，HMAC 签名 | 回调收到 `replyTo="evt-p27-1"`，正文含发送者 ID | 入站 `senderId="webhook-user-1"`，出站 `state=sent`，`outboxSent=1` |
| `telegram` | 长轮询 `getUpdates`，`from.id=7`、`chat.id=-1001` | `sendMessage` 请求体 `chat_id=-1001`、`reply_to_message_id=42` | 入站 `senderId="7"`，出站 `state=sent` |
| `feishu` | 事件回调 `im.message.receive_v1`，`message_id=om-p27` | 回复打到 `/open-apis/im/v1/messages/om-p27/reply` | 入站 `senderId="ou-p27"`，出站 `state=sent` |

三个 runtime 分别跑在 `127.0.0.1:8801` / `8802` / `8803`，验收后已停止；临时项目在 `%TEMP%\hbot-p27-*`，只作现场证据，不随仓库交付。

### 16.3 这轮修掉的真实缺口

- **`hbot check` 只认 3 个平台**：`crates/hbot-cli/src/check.rs` 的 `KNOWN_PLATFORMS` 与 `hbot-rpc` 的 `runtime::PLATFORMS` 脱节，新建 `webhook` 项目会被警告“平台未识别”。已补齐 10 个 native 平台，并加测试遍历全部平台；名单仍需与 runtime 手工同步。
- **Web 把私聊 `externalId` 当玩家 ID**：QQ 私聊的 `externalId` 是 openid，飞书 p2p 的却是 `chat_id`（`oc_*`）。已改为会话标题只显示 kind + externalId，玩家从入站 `senderId` 归纳；单人显示“玩家 <id>”，多人显示“发送者 N 人”，无记录显示“发送者未记录”。隐私说明也按平台区分：QQ 说“openid 不是 QQ 号”，其它平台说“平台侧用户 ID，不是登录账号”。
- **飞书把 `event_id` 当被动回复消息 ID**：`normalize` 原先用 `header.event_id` 填 `external_id`，`passive_reply_id` 于是把 `evt-*` 拼进 `/messages/{id}/reply`。真实飞书会以“消息不存在”拒绝，假服务却返回 200，差点漏过。已改用 `message_id`（`om-*`），单测断言 `external_id == "om-1"`。旧飞书库已有的入站仍以 `evt-*` 作去重键，不会自动改写。

### 16.4 适配器测试补强

`crates/hbot-adapters/tests/platforms_http.rs` 新增两条发送者 ID 显式断言：Telegram 入站 `sender_id == "7"`（不是 `chat.id`），钉钉单聊 `sender_id == "staff-1"`（不是会话 ID）。当前 14 个 loopback 用例全过；`platforms_real.rs` 的 6 个真实凭据用例仍 `ignored`。

### 16.5 仍未验收

- 飞书 / 企微 / 钉钉 / Discord / Telegram 没有公网真实账号，真实凭据 gate 仍未打开。
- QQ 新入站的 `sender_id` 列落库没有被新消息复验；旧 15 条靠 `bot_history` 读取回填。
- Web 只跑了 vitest 与构建，没有重新打开真实桌面 WebView 检查飞书 p2p / 多发送者的排版。

## 17. P28：群管能力从契约到真实 runtime

### 17.1 范围

ZeroBot-Plugin 的功能清单里，群管是第一批必须由宿主提供、不能交给项目代码直接做平台协议的能力。P28 先做这一块：`ctx.group.perform(action, options)` 从 `hbot.json` 能力声明，经 QuickJS 参数解析、槽位白名单、平台 ID 校验，到 OneBot 11 action；当时不做功能包注册表，也不扩到其它平台。后续在同一契约上补了 QQ 官方与 Telegram 的映射，见 §17.7。

### 17.2 装配顺序

`SandboxHandler` 必须在 `Supervisor` 之前构造（它要作为 `HandlerExecutor` 传给 `SupervisorDeps`），而群管只能由 supervisor 的适配器执行。解法是 `LateGroupSink`：先在 `SandboxCapabilities` 里装一个空壳，`Supervisor::new` 之后、`supervisor.start()` 之前绑定 `BotHandle`，所以 `onStart` 就能执行群管动作。绑定前调用返回 `HBOT_GROUP_UNAVAILABLE`，不静默成功。

每次新建 isolate 都在 `compile.rs` 里现读 `capabilities.group`，与 `timer` / `jobs` / `files` 同一条纪律：改清单后热重载生效，不靠启动时缓存。

### 17.3 真实链路

用本机假 OneBot 11 WebSocket 服务端 + 真 `hbot serve`（`127.0.0.1:8805`）+ 真 Store + 真 QuickJS handler：

1. 假服务端推入站群消息 `/mute 20001 600`（`group_id=30001`、`user_id=20001`、`message_id=4321`）；
2. handler 调 `ctx.group.perform('mute', { conversationId: ctx.conversationExternalId, user: '20001', durationSeconds: 600 })`；
3. 线上收到 `set_group_ban { group_id: 30001, user_id: 20001, duration: 600 }`；
4. handler 回复 `mute:ok`，线上收到 `send_group_msg`，`group_id=30001`，消息段含 `reply` + `text`；
5. 假服务端回 `status=ok`，出站账本 `state=sent`。

验收后 runtime 与假服务端都已停止，端口 `8804` / `8805` 已释放。临时项目在 `%TEMP%\hbot-p28-group`，不随仓库交付。

### 17.4 这轮修掉的真实缺口

- **生产装配原本是空白名单**：`SandboxCapabilities` 没有 `group` 字段，`start.rs` 没把适配器 sink 传给沙箱，运行时所有群管调用都会 `HBOT_GROUP_NOT_DECLARED`。P28 补齐了 `group` 字段、`declared_group`、`LateGroupSink` 与 `start.rs` 的绑定。
- **E2E 暴露的错误用法**：示例 handler 最初把 `ctx.conversationId`（库里的 UUID）当平台群号，OneBot 适配器报 `HBOT_GROUP_INVALID`。正确字段是 `ctx.conversationExternalId`；`ctx.messageId` 是库里的行主键，撤回要用 `ctx.externalId`（且 OneBot 的兜底键不是平台消息 id）。这条已写进 `docs/07` §3.7。
- **`hbot.json` 的 `limits.handlerMs` 超上限会让整份清单失效**：E2E 第一次用了 3000，`hbot check` 直接报 `HBOT_MANIFEST_INVALID`，运行时退回默认清单、`capabilities.group` 一起丢了。这不是代码 bug，但说明“清单非法时编译仍可能继续”会让能力声明静默消失；排查群管“没声明”时先跑 `hbot check`。

### 17.5 验证

- `cargo test -p hbot-core bot_action -q`：5 passed。
- `cargo test -p hbot-code -q`：238 passed（含 `GroupSlot` 5 条、`group_capabilities_parse_and_reject_unknown_actions`、d.ts 漂移）。
- `cargo test -p hbot-adapters --test onebot_client -q`：6 passed / 1 ignored；新增 `group_actions_use_documented_onebot_wire_shapes`，用真实 WebSocket 断言 8 个请求的 `action` 与 `params`。
- `cargo test -p hbot-adapters --test qq_send -q`：9 passed（含 `group_admin_actions_use_documented_qq_wire_shapes`）。
- `cargo test -p hbot-adapters --test platforms_http telegram_group_actions_post_documented_bodies -q`：1 passed。
- `cargo test -p hbot-rpc --test qq_runtime -q`：9 passed（含 `qq_group_actions_map_to_openids_and_refuse_unsupported_kinds`）。
- `cargo clippy -p hbot-core -p hbot-code -p hbot-bot -p hbot-adapters -p hbot-rpc --all-targets -- -D warnings`：通过。
- E2E：见 §17.3。

### 17.6 边界

- 群管契约与调用链是平台无关的：`ctx.group.perform → GroupSlot → GroupActionSink → BotAdapter::group_action → 具体适配器`。OneBot 11、QQ 官方、Telegram、Discord、飞书已映射；钉钉、企微、webhook、local、custom 仍返回 `HBOT_GROUP_UNSUPPORTED`（Discord 见 §17.9，飞书见 §17.11）。
- 平台能力不是“所有动作都一样”：QQ 官方有 `mute` / `unmute` / `kick` / `recall` / `approve_join` / `reject_join`；Telegram 有 `mute` / `unmute` / `kick` / `recall` / `set_whole_ban` / `set_title`，`set_card` 与 `set_admin` 没有等价能力。完整矩阵见 `docs/07` §3.7。
- 能力面板不再把 `receive` / `send` 在每个平台重复一遍：这两个和命令路由、功能包、会话状态、AI、HTTP、定时、群管契约都归入「通用能力」；平台行只显示自己的 `health`、`attachment`、`ws-gateway`、`challenge` 等专属标签，以及 `platform_catalog` 里真实存在的 `group:<action>`。没有 group 标签的平台显示“群管：不支持”，与 `HBOT_GROUP_UNSUPPORTED` 对齐。
- 没有真实 NapCat / LLOneBot 账号验收；假服务端覆盖请求形状与回包路径，不覆盖平台权限、风控与“管理员才能踢人”这类平台侧拒绝。QQ 官方群管也没有真实账号验收。
- 群管只挂 `onMessage` 的 ctx；`onSchedule` / `onJob` / `onResume` / `onWebhook` 没有 `group`，定时禁言要等这些钩子显式带会话。

### 17.7 扩到 QQ 官方与 Telegram（2026-12-01）

契约层没有改：`GroupActionKind` 当时仍是 8 个动作（§17.41 已扩到 10 个），白名单、参数长度、禁言范围、错误码全部复用。两个适配器只实现“自己平台能表达的子集”，其余动作在 `group_action` 里显式返回 `Unsupported`：

- **QQ 官方**：`hbot-adapters` 新增 `delete_json`；`QqSender` 增加 `mute_group_member` / `unmute_group_member` / `remove_group_member` / `recall_group_message`。禁言走 `POST /v2/groups/{group_openid}/restrict_chat_setting`（`op=add` + RFC3339 `mute_expire_at`，`op=del` 解禁），踢人走 `batch_remove_members`，撤回走 `DELETE /v2/groups/{group_openid}/messages/{message_id}`。`QqAdapter` 用 `GroupAdmin` 端口在 `subscribe()` 时绑定 `QqSender`，未订阅时返回 `HBOT_GROUP_UNAVAILABLE`。
- **Telegram**：`TelegramClient` 增加 `restrictChatMember` / `banChatMember` / `unbanChatMember` / `deleteMessage` / `setChatPermissions` / `setChatAdministratorCustomTitle`。`kick` 是 `ban` + `unban` 两步（Telegram 没有单步“踢出但可再加入”），第二步失败明确报错；`set_whole_ban` 用 `setChatPermissions` 改默认发送权限，语义最接近但不是 OneBot 的“全员禁言开关”；`set_title` 只对管理员生效，且本地拒绝超过 16 字符的头衔。
- **测试**：`qq_send` 的 `group_admin_actions_use_documented_qq_wire_shapes` 断言 4 条真实请求；`platforms_http` 的 `telegram_group_actions_post_documented_bodies` 断言 7 个请求体；`qq_runtime` 的 `qq_group_actions_map_to_openids_and_refuse_unsupported_kinds` 断言 openid 映射、4 个不支持动作与未订阅错误码。

### 17.8 功能包底座：清单、路由、限流、会话状态（2026-12-01）

这轮把 ZeroBot 类“具体玩法”收进项目 TypeScript，只把横切面留在 Rust：

- **清单**：`hbot-code::feature` 扫描 `src/features/*/feature.json`，`deny_unknown_fields`；`id` 必须等于目录名，命令全项目唯一，能力格式受限；坏清单是编译错误（`HBOT_FEATURE_INVALID`），不静默跳过。`FeatureRegistry::manifest_paths` 进指纹缓存，只改清单也会触发重编译。
- **运行时快照**：`SandboxHandler::feature_states` 读 `bot_features`，按清单顺序合成 `FeatureState[]` 放进事件 JSON；`build_event` 灌进 `FeatureSlot`，JS `ctx.feature.enabled/config/list` 只读它。每个事件覆盖或清空，isolate 不继承上一条消息的开关。
- **命令路由**：`route_command(text, states)` 只匹配**本会话已启用**的功能包；首词允许一个 `/` 前缀、去掉开头 `@机器人`。命中后事件多一个 `ctx.command = { featureId, name, args, raw }`；未命中/被关掉时没有这个字段。
- **宿主限流**：`FeatureRateLimiter` 按 `(feature, conversation)` 与 `(feature, conversation, sender)` 两个滑动一分钟窗口检查；`feature.json` 的 `rateLimit` 为 0 表示不限。超限时宿主直接回复“操作太频繁，请稍后再试。”，不进入 isolate。
- **存储**：`0014_bot_features.sql`，主键 `(bot_id, conversation_id, feature_id)`；`enabled` 为 0/1，`config_json` 默认 `{}`，`updated_at` 是 Unix 毫秒。`Store::list_bot_features` / `set_bot_feature` 走同一条 db 线程。
- **RPC**：`bot_features` / `bot_feature_set`；`config: null` 保留原配置，`Some` 必须是 JSON 对象；返回写入后的完整 `FeatureView[]`。会话不存在 `-32001`，会话不属于该 bot 返回 invalid，功能包不在清单里返回 invalid。§17.32 又补了项目级只读目录 `project_features` 和删除覆盖的 `bot_feature_reset`。
- **模板**：`community` 模板当时先改成十七个功能包（`system` / `checkin` / `rules` / `guard` / `keyword` / `dice` / `draw` / `rank` / `poll` / `quote` / `pick` / `translate` / `guess` / `fortune` / `weather` / `music` / `rss`），后由 §17.10 扩到二十个，§17.12 扩到二十四个，§17.13 扩到二十八个，§17.14 扩到三十二个，§17.15 扩到三十六个，§17.16 扩到四十二个，§17.17 扩到四十四个，§17.18 扩到四十七个，§17.19 扩到五十个，§17.20 增强五个已有包，§17.21 扩到五十三个，§17.22 扩到五十七个，§17.23 扩到五十九个，§17.24 扩到六十个，§17.25 扩到六十一个，§17.26 扩到六十二个；`scaffold_template` 现在会递归创建 `src/features/...` 父目录；`every_declared_template_scaffolds_a_loadable_and_compilable_project` 仍然覆盖 11 个模板的编译。
- **验证**：`cargo test -p hbot-code`（251 lib + 集成）、`hbot-rpc --lib` 548 passed；`community_template_flow` 当时用真 isolate 走 17 包，§17.10 已扩到 20 包，§17.12 已扩到 24 包，§17.13 已扩到 28 包，§17.14 已扩到 32 包，§17.15 已扩到 36 包，§17.16 已扩到 42 包，§17.17 已扩到 44 包，§17.18 已扩到 47 包，§17.19 已扩到 50 包，§17.21 已扩到 53 包，§17.22 已扩到 57 包，§17.23 已扩到 59 包，§17.24 已扩到 60 包；另用真 `hbot serve` + 假 OneBot 跑通 12 包版本的 10 步（`/帮助`、`/规则`、`/roll 2d6`、`/签到`、`/排行榜`、`/投票`/`/投`/`/结束投票`、`/选择`、`/关键词`），`bot_features` / `bot_feature_set` 在活运行时把 `checkin.config` 写成 `{"pointsPerDay":7}` 并读回。天气、点歌、订阅包只验证了未授权 HTTP 的失败提示，未验证真实第三方接口。
- **边界（当时）**：`ctx.feature` 只挂 `onMessage`；`onSchedule` / `onJob` / `onResume` / `onWebhook` 没有功能包面。当时 `bot_features` 只有会话级，没有 Bot 级默认值，新会话用清单 `defaultEnabled`；§17.33 已补 Bot 默认层。

### 17.9 Discord 群管：4 个动作（2026-12-01）

Discord 的群管不走 OneBot 那套 action；本轮只接 4 个边界清楚的动作。Discord 的成员昵称虽然可以用 `nick` 改，但这一轮没有把 `set_card` 接进来；管理员/全员禁言/头衔也没有直接等价接口。

- **`mute` / `unmute`**：先把入站会话的 channel ID 用 `GET /channels/{channel_id}` 反查 `guild_id`，再 `PATCH /guilds/{guild_id}/members/{user_id}`。禁言写 `communication_disabled_until` 的 RFC3339 UTC 时间，解禁写 `null`。Discord 单次 timeout 最多 28 天，适配器在本地拒绝超过 28 天的请求，不悄悄截断。
- **`kick`**：`DELETE /guilds/{guild_id}/members/{user_id}`，是踢出而不是封禁。
- **`recall`**：`DELETE /channels/{channel_id}/messages/{message_id}`。
- **明确不映射**：`set_card` / `set_admin` / `set_whole_ban` / `set_title` 返回 `HBOT_GROUP_UNSUPPORTED`；`set_card` 的 `nick` 字段留到后续需要时再接，不用角色/权限接口硬凑管理员、全员禁言和头衔。
- **未订阅**：适配器还没有 `DiscordClient` 时返回 `HBOT_GROUP_UNAVAILABLE`，不假装成功。
- **能力目录**：`platform_catalog` 的 Discord 行增加 `group:mute` / `group:unmute` / `group:kick` / `group:recall`，测试从“Discord 0 个”改为“4 个”。
- **测试**：`cargo test -p hbot-adapters --test platforms_http discord_group_actions_lookup_guild_then_timeout_kick_and_delete` 用真实 loopback HTTP 断言频道反查、`PATCH` 两次（禁言/解禁）、`DELETE` 成员、`DELETE` 消息和 RFC3339 时间，并断言超过 28 天的 timeout 在本地被拒绝；没有真实 Discord 凭据，平台权限与风控仍未验收。

### 17.10 三个纯文本功能包：塔罗、扑克、猜单词（2026-12-01）

这一批只动 `community` 模板和清单，不新增宿主能力；三个包都能在 `HttpConfig::deny_all()` 的 isolate 里运行：

- **`tarot`**：`/塔罗` 随机抽 22 张大阿卡纳之一，随机正位/逆位；`/解塔罗 愚者` 查正逆位牌义。文本娱乐，不声称预测，不生成图片。
- **`poker`**：`/抽扑克`、`/poker 3`、`/发牌 5` 从 52 张牌里无重复抽 1–5 张；纯文本。
- **`wordle`**：`/猜单词` 开一局，`/猜词 crane` 猜 5 字母英文词，最多 6 次；状态 KV `wordle:<conversationId>:<senderId>`，30 分钟 TTL；`/结束猜词` 主动作废。反馈用 🟩/🟨/⬜，不依赖图片。
- **清单/入口**：三个目录各 `feature.json` + `index.ts`；`templates/main/community.ts` 增加 import 与 `ROUTED`；`community_feature_files()` 从 34 个文件增到 40 个；`community_template_flow` 的断言从 17 包改为 20 包，并新增 `/塔罗`、`/解塔罗 愚者`、`/poker 3`、`/猜单词`、`/猜词 crane` 五个断言。
- **验证**：`cargo test -p hbot-code --lib` 251 passed；`cargo test -p hbot-code --test community_template_flow` 通过（20 包、真 isolate、全禁 HTTP）；`cargo test -p hbot-adapters --test platforms_http discord_group_actions_lookup_guild_then_timeout_kick_and_delete` 与 `cargo test -p hbot-rpc --lib group_capability_tags_match_the_adapter_matrix` 通过；`cargo fmt --all -- --check`、`cargo clippy -p hbot-adapters -p hbot-rpc -p hbot-code --all-targets -- -D warnings` 通过。Web 侧 `npm -C apps/web run typecheck`、`npm -C apps/web test`（94 个文件 / 1055 tests）、`npm -C apps/web run build` 与 `check:budget` 通过。

### 17.11 飞书群管：4 个动作（2026-12-01）

飞书的群管接口和 OneBot/Telegram 不同，按平台文档只接 4 个可表达的动作：

- **`kick`**：`DELETE /open-apis/im/v1/chats/{chat_id}/members?member_id_type=open_id`，请求体 `{"id_list":[open_id]}`。每次最多 50 个用户或 5 个机器人；只有群主、管理员，或创建群且具备 `im:chat:operate_as_owner` 的机器人能移出他人。
- **`recall`**：`DELETE /open-apis/im/v1/messages/{message_id}`。机器人能撤回自己发的消息；撤回他人消息需要群主/管理员身份，并受企业撤回时限限制。
- **`set_admin`**：`POST /open-apis/im/v1/chats/{chat_id}/managers/add_managers?member_id_type=open_id` 或 `delete_managers`，请求体 `{"manager_ids":[open_id]}`。只有群主能操作，普通群最多 10 个管理员。
- **`set_whole_ban`**：`PUT /open-apis/im/v1/chats/{chat_id}/moderation?user_id_type=open_id`，`moderation_setting=only_owner` 禁言，`all_members` 恢复。只有群主，或群创建者且具备 `im:chat:operate_as_owner`，才能调用。
- **明确不映射**：`mute` / `unmute` / `set_card` / `set_title` 返回 `HBOT_GROUP_UNSUPPORTED`。飞书没有成员级禁言、机器人改群名片/头衔的等价接口；不要用 `moderator_list` 硬凑单人禁言。
- **未订阅**：适配器还没有 `FeishuClient` 时返回 `HBOT_GROUP_UNAVAILABLE`，不假装成功。
- **能力目录**：`platform_catalog` 的飞书行增加 `group:kick` / `group:recall` / `group:set_admin` / `group:set_whole_ban`，测试断言 4 个；钉钉等当时仍为 0，企业微信后来由 §17.44 补了 1 个 `group:kick`。
- **测试**：`feishu_group_actions_kick_recall_admin_and_moderation` 用真实 loopback HTTP 断言 6 条请求的方法、路径、查询参数和 JSON body；没有真实飞书应用凭据，群主/管理员权限与平台风控仍未验收。
- **真实凭据冒烟**：`platforms_real.rs` 新增 7 个 `#[ignore]` 用例，默认不跑；只有 `HBOT_REAL_GROUP_SMOKE=1` 才读取真实凭据。撤回机器人自己的消息只要求 `HBOT_REAL_FEISHU_MESSAGE_ID` / `HBOT_REAL_DISCORD_MESSAGE_ID`；管理员、全员禁言、Discord timeout、两边踢人各自还有 `HBOT_REAL_GROUP_ALLOW_ADMIN` / `..._ALLOW_BAN` / `..._ALLOW_TIMEOUT` / `..._ALLOW_KICK` 二级开关。测试只打印“passed / 缺哪个变量”，不打印 token、secret 或成员 ID。`.env.example` 已列变量名，真实值不要进仓库。

### 17.12 四个纯 TS 功能包：发言统计、睡眠、漂流瓶、猜成语（2026-12-01）

这一批继续只动 `community` 模板和清单，不新增宿主能力；四个包都能在 `HttpConfig::deny_all()` 的 isolate 里运行：

- **`chatcount`**：`/发言统计` 读本会话最近 50 条历史，按发送者统计用户消息数，最多显示前 10；不写 KV，也不把局部统计说成全量排行。
- **`sleep_manage`**：`/晚安` 记录最近一次入睡时间，`/早安` 结算时长并删除记录，`/睡眠` 查看当前记录；按会话 + 发送者隔离，UTC+8 计算，2 天 TTL。不设定时提醒，不做跨群共享。
- **`drift_bottle`**：`/扔漂流瓶 内容` 写入本会话的文本瓶子，`/捞漂流瓶` 随机捞一个并删除，`/漂流瓶` 看剩余数量；7 天 TTL，不保存发送者，不支持图片/语音。
- **`handou`**：`/猜成语` 开一局，`/猜成语 一马当先` 猜 4 字成语，最多 8 次；按会话存 KV，10 分钟 TTL；回答只提示“正确位置的字数”，不直接泄题。题库是 20 个常见成语，不是完整词典。
- **清单/入口**：四个目录各 `feature.json` + `index.ts`；`templates/main/community.ts` 增加 import 与 `ROUTED`；`community_feature_files()` 从 40 个文件增到 48 个；`community_template_flow` 的断言从 20 包改为 24 包，并新增 `/发言统计`、`/晚安` + `/早安`、`/扔漂流瓶` + `/捞漂流瓶`、`/猜成语` + `/猜成语 一马当先` 断言。
- **能力声明**：`template_manifest_skeleton` 的 `community` 分支现在同时声明 `state.kv` 和 `state.history`；否则 `chatcount` 在真实项目里会因未声明历史能力直接 `HBOT_STATE_NOT_DECLARED`。
- **验证**：`cargo test -p hbot-code --lib`、`cargo test -p hbot-code --test community_template_flow`、`cargo fmt --all -- --check`、`cargo clippy -p hbot-code --all-targets -- -D warnings`；Web 侧不涉及 UI 改动，沿用既有闸门。

### 17.13 四个纯 TS 功能包：笑话、求签、文字反转、聊天热词（2026-12-01）

这一批仍然只动 `community` 模板和清单，不新增宿主能力；四个包都可在 `HttpConfig::deny_all()` 的 isolate 里运行：

- **`joke`**：`/笑话` / `/讲笑话` 从 20 条内置笑话里随机抽一条；不接外部笑话 API、不发图片。
- **`omikuji`**：`/求签` 从 15 支本地签文里随机抽一支，显示“第 N 签 · 大吉/吉/中吉/小吉/末吉/凶”；不是真实寺院求签，也不生成签图。
- **`chrev`**：`/反转 文字` 用 `Array.from` 按 Unicode 码点倒序，避免拆坏 emoji 代理对；最多 200 字。组合字符不保证视觉上的单字，这是文本反转的边界。
- **`word_count`**：`/热词` 读本会话最近 50 条历史，只统计 inbound；中文按连续汉字的二元组切，英文/数字按单词切，过滤一组常见停用词，至少出现 2 次才进入前 10。它是“最近群里在聊什么”的轻量统计，不是 NLP 分词，也不是全量统计。
- **清单/入口**：四个目录各 `feature.json` + `index.ts`；`templates/main/community.ts` 增加 import 与 `ROUTED`；`community_feature_files()` 从 48 个文件增到 56 个；`community_template_flow` 的包数断言从 24 改为 28，并新增 `/笑话`、`/求签`、`/反转 你好`、`/热词` 断言。
- **测试夹具**：`HISTORY_CONVERSATION` 的三条入站文本改成 `火锅 火锅 烧烤` / `火锅 真好吃` / `今天 吃 火锅`，让 `/热词` 能稳定断言“火锅：4 次”；`/发言统计` 只按发送者计数，不受文本变化影响。
- **验证**：`cargo test -p hbot-code --lib`、`cargo test -p hbot-code --test community_template_flow`、`cargo fmt --all -- --check`、`cargo clippy -p hbot-code --all-targets -- -D warnings`；Web 侧不涉及 UI 改动。

### 17.14 四个纯文本功能包：菜谱、投胎、CP 短打、抽象话（2026-12-01）

这一批仍然只动 `community` 模板和清单，不新增宿主能力；四个包都可在 `HttpConfig::deny_all()` 的 isolate 里运行：

- **`dish`**：`/菜谱 番茄炒蛋` 返回食材、4 步做法和一条提示；`/菜谱` / `/菜谱 列表` 列出 12 道家常菜。菜谱是项目自带文本，不是完整菜谱库，也不访问网络。
- **`reborn`**：`/投胎` 从虚构地域、身份、天赋、人生预告各抽一条组合；不映射真实国家、民族、宗教或具体人物。
- **`cpstory`**：`/cp 小明 小红` 从 12 个原创模板抽一段双人短打，名字最多 20 字；不读取用户资料、不生成图片，模板只用于群聊娱乐。
- **`chouxianghua`**：`/抽象话 今天上班好累` 用 30 组固定词做长词优先替换，输出“今儿搬砖累麻了”这类文本；不是翻译，也不是模型生成。
- **清单/入口**：四个目录各 `feature.json` + `index.ts`；`templates/main/community.ts` 增加 import 与 `ROUTED`；`community_feature_files()` 从 56 个文件增到 64 个；`community_template_flow` 的包数断言从 28 改为 32，并新增 `/菜谱 番茄炒蛋`、`/投胎`、`/cp 小明 小红`、`/抽象话 今天上班好累` 断言。
- **验证**：`cargo test -p hbot-code --lib`、`cargo test -p hbot-code --test community_template_flow`、`cargo fmt --all -- --check`、`cargo clippy -p hbot-code --all-targets -- -D warnings`；Web 侧不涉及 UI 改动。

### 17.15 四个纯文本/常驻功能包：复读、词库、疯狂星期四、舔狗日记（2026-12-01）

这一批仍然只动 `community` 模板和清单，不新增宿主能力；四个包都可在 `HttpConfig::deny_all()` 的 isolate 里运行：

- **`breakrepeat`**：没有命令，挂在 `ALWAYS`；按会话记住上一条普通消息，连续第 3 条相同文本提醒一次并清记录，10 分钟 TTL。命令消息（`/` 开头）直接跳过，避免把 `/签到` 当复读。
- **`thesaurus`**：没有命令，默认关闭；配置 `entries: [{ match, replies, exact? }]`，普通消息命中后从多条候选回复里均匀随机选一条。它不抢 `/命令`，也没有权重和多词库，定位是 `keyword` 的多回复版。
- **`kfccrazythursday`**：`/疯狂星期四` 从 12 条玩梗文案里抽一条，每条都带“玩梗，不收钱”的声明；不接支付、不发图片。
- **`tiangou`**：`/舔狗日记` 从 20 条自嘲文本里抽一条，带“自嘲文学，别当真；也别拿去打扰别人”的尾巴；不读用户资料、不指向具体的人。
- **清单/入口**：四个目录各 `feature.json` + `index.ts`；`templates/main/community.ts` 增加 import，`ROUTED` 加 `kfccrazythursday` / `tiangou`，`ALWAYS` 加 `breakrepeat` / `thesaurus`；`community_feature_files()` 从 64 个文件增到 72 个；`community_template_flow` 的包数断言从 32 改为 36，并新增 `/疯狂星期四`、`/舔狗日记`、暗号词库、连续三次复读断言。
- **验证**：`cargo test -p hbot-code --lib`、`cargo test -p hbot-code --test community_template_flow`、`cargo fmt --all -- --check`、`cargo clippy -p hbot-code --all-targets -- -D warnings`；Web 侧不涉及 UI 改动。

### 17.16 六个本地功能包：加解密、抽签、颜文字、钓鱼、日语语法、钱包（2026-12-01）

这一批仍然只动 `community` 模板和清单，不新增宿主能力；六个包都可在 `HttpConfig::deny_all()` 的 isolate 里运行：

- **`crypter`**：`/加密 文本` / `/解密 文本`；英文 ROT13，CJK 基本区汉字做 +13 循环偏移，解密反向偏移。可逆，但不是安全加密；中文会变成生僻字。
- **`drawlots`**：`/抽签` 抽一支，`/抽签 3` 抽 1–5 支，允许重复；12 支本地短签。不做图片签，也不写 KV。
- **`emozi`**：`/颜文字 开心` 按 14 种情绪取一个颜文字；没有参数时随机；纯文本映射，不生成图片。
- **`mcfish`**：`/钓鱼` 30 秒冷却，钓到的鱼写入按会话 + 发送者的鱼篓，20 条上限；`/鱼篓` 看最近 10 条；`/卖鱼` 把鱼篓换成 `coins:`，供 `wallet` 读取。鱼种、重量、估价都是本地随机，不是真实钓鱼数据。
- **`nihongo`**：`/日语语法 は` 返回 10 条基础助词/句型速查卡；只覆盖入门常见用法，不是教材或变形引擎。
- **`wallet`**：`/钱包` 只读汇总 `checkin` 的 `points:` 与 `mcfish` 的 `coins:`；不支持转账，也没有独立账本。
- **清单/入口**：六个目录各 `feature.json` + `index.ts`；`community.ts` 增加 import 与 `ROUTED`；`community_feature_files()` 从 72 个文件增到 84 个；`community_template_flow` 的包数断言从 36 改为 42，并新增 `/加密` / `/解密`、`/抽签 3`、`/颜文字 开心`、`/日语语法 は`、`/钓鱼` → `/鱼篓` → `/卖鱼` → `/钱包` 断言。
- **验证**：`cargo test -p hbot-code --lib`、`cargo test -p hbot-code --test community_template_flow`、`cargo fmt --all -- --check`、`cargo clippy -p hbot-code --all-targets -- -D warnings`；Web 侧不涉及 UI 改动。

### 17.17 两个公版文本包：百人一首、书评（2026-12-01）

这一批仍然只动 `community` 模板和清单，不新增宿主能力；两个包都可在 `HttpConfig::deny_all()` 的 isolate 里运行：

- **`hyaku`**：`/百人一首` 随机一首，`/百人一首 1` 按序号查看，也支持按歌人名字查；本地只收 10 首公版和歌，附中文意译。不是全 100 首，也不是学术译本。
- **`book_review`**：`/书评` 随机一条，`/书评 论语` 按书名/篇名查；本地 10 条公版书摘 + 一句短评。不接豆瓣/微信读书，不抓外部书评，也不冒充完整书评。
- **清单/入口**：两个目录各 `feature.json` + `index.ts`；`community.ts` 增加 import 与 `ROUTED`；`community_feature_files()` 从 84 个文件增到 88 个；`community_template_flow` 的包数断言从 42 改为 44，并新增 `/百人一首 1`、`/书评 论语` 断言。
- **验证**：`cargo test -p hbot-code`、`cargo test -p hbot-code --test community_template_flow`、`cargo fmt --all -- --check`、`cargo clippy -p hbot-code --all-targets -- -D warnings`；Web 侧不涉及 UI 改动。

### 17.18 三个自有文本编码包：b14、六十四卦、天城文（2026-12-01）

这一批仍然只动 `community` 模板和清单，不新增宿主能力；三个包都可在 `HttpConfig::deny_all()` 的 isolate 里运行：

- **`b14`**：`/b14加密 文本` / `/b14解密 密文`；把每个 UTF-16 码元拆成两个 14 位字表下标，输出 CJK 基本区字符。HBot 自有格式，不与 ZeroBot 的 base16384/TEA 互通。
- **`base64gua`**：`/六十四卦加密 文本` / `/六十四卦解密 密文`；用 U+4DC0–U+4DFF 的 64 个六十四卦符号，每个 UTF-16 码元写 3 个符号。不是原版 base64卦，也没有 TEA。
- **`baseamasiro`**：`/天城文加密 文本` / `/天城文解密 密文`；用 U+0900–U+093F 的 64 个码位，同样是每个码元 3 个符号。不是梵语转写，不与原版互通。
- **清单/入口**：三个目录各 `feature.json` + `index.ts`；`community.ts` 增加 import 与 `ROUTED`；`community_feature_files()` 从 88 个文件增到 94 个；`community_template_flow` 的包数断言从 44 改为 47，并新增三组“加密 → 提取密文 → 解密 → 原文”的往返断言。
- **验证**：`cargo test -p hbot-code`、`cargo test -p hbot-code --test community_template_flow`、`cargo fmt --all -- --check`、`cargo clippy -p hbot-code --all-targets -- -D warnings`；Web 侧不涉及 UI 改动。

### 17.19 三个本地文本包：一言、缩写、主播语录（2026-12-01）

这一批仍然只动 `community` 模板和清单，不新增宿主能力；三个包都可在 `HttpConfig::deny_all()` 的 isolate 里运行：

- **`hitokoto`**：`/一言` 随机返回 20 条本地短句之一，带“本地一言（不接 hitokoto API）”尾巴；不做分类、作者、出处查询。
- **`nbnhhsh`**：`/缩写 yyds` 查 20 条本地网络缩写；`/缩写` 列出词表，未知词只提示未收录，不猜测。不是 nbnhhsh API。
- **`vtb_quotation`**：`/主播语录` 从 20 条原创虚拟主播口吻里抽一条；不指向真实主播，也不抓取 VTB 语料。
- **清单/入口**：三个目录各 `feature.json` + `index.ts`；`community.ts` 增加 import 与 `ROUTED`；`community_feature_files()` 从 94 个文件增到 100 个；`community_template_flow` 的包数断言从 47 改为 50，并新增 `/一言`、`/缩写 yyds`、`/主播语录` 断言。
- **验证说明**：本轮运行时发现本机 `link.exe` 随 `D:\Dev\VSBuildTools` 一起消失，`cargo test`/`cargo check` 在编译 build script 时无法链接；本轮改用 Deno 对三个新包的 `onMessage` 做本地运行验证，Rust 侧测试与 clippy 待工具链恢复后补跑。

### 17.20 完善已有功能包：连续签到、财富榜、活跃跨度、风控词与睡眠平均（2026-12-01）

这一轮不新增功能包，仍然保持 **50 个**；只补五个已有包的局部能力，避免把“有包”当成“功能完整”。

- **`checkin`**：新增 `streak:` 状态，按 UTC+8 记录连续签到天数；断签从 1 重新计数。每连续 7 天固定额外 +7 分，`pointsPerDay` 仍然只控制基础积分。`/我的` 现在同时显示积分与连续天数；`/签到` 首次、重复签到、断签后重置都有明确文案。连续记录 TTL 4 天，避免长期占用 KV。
- **`rank`**：保留 `/排行榜` 的积分榜，新增 `/财富榜`（别名 `/wealth`），把 `points:` 与 `coins:` 汇总为总财富，并显示“积分 + 鱼币”的拆分。它仍是最多各扫 200 个键、取前 10 的示例级榜单，不是独立账本或全量排行。
- **`chatcount`**：在原有发言数统计上增加参与人数与最近 50 条历史的时间跨度；跨度按首尾 `at` 计算，少于 1 分钟显示“不到 1 分钟”。它仍然只是最近 50 条的局部统计，不冒充全量聊天时长。
- **`guard`**：默认风控词保持不变，新增 `ctx.feature.config('guard').words` 覆盖词表；最多 50 个词，空白词忽略，传空数组就是只保留刷屏提醒、不做词命中。它仍然只提醒和记 KV，不自动踢人/禁言。
- **`sleep_manage`**：除当前“晚安”记录外，新增最近 7 次已结算睡眠的 `sleep-history:` 记录；`/早安` 和 `/睡眠` 都会显示平均时长。它仍然不做定时提醒，也不跨群共享。
- **清单/测试**：`feature.json` 更新 `checkin` / `rank` / `chatcount` / `guard` / `sleep_manage` 的描述与 `rank` 命令；`manifest.rs` 生成的 community `AGENTS.md` 说明当时同步为五十个包，并补上 `streak:`、`sleep-history:` 与 `guard.words`（随后 §17.21 改为五十三个包、§17.22 改为五十七个包、§17.23 改为五十九个包、§17.24 改为六十个包、§17.25 改为六十一个包、§17.26 改为六十二个包）；`community.ts` 不需要新增 import，`community_feature_files()` 当时仍为 100 个文件；`community_template_flow` 增加连续签到、`/财富榜`、参与人数与活跃跨度、自定义风控词、睡眠平均断言。
- **验证说明**：本机仍缺 `link.exe`，Rust 测试没有补跑；新增 Deno 测试 `quality_packages_test.ts` 直接调用五个包的 `onMessage`，覆盖连续签到、断签重置、第 7 天奖励、积分/财富双榜、发言统计与活跃跨度、自定义风控词、睡眠平均，结果为 **6 passed**。`cargo fmt --all -- --check` 通过。

### 17.21 三个公开 HTTP API 包：GitHub、B 站解析、Warframe（2026-12-01）

这一批开始接外部 API，但只选**不需要私钥、只读、只返回文本**的公开接口；三个包都默认关闭，打开前必须把域名加进 `permissions.http`。

- **`github`**：`/github rust` / `/gh rust`，调用 GitHub Search API 搜索公开仓库，返回前 3 个仓库名、星数、描述和链接。不带 token，所以受未认证速率限制；不读私有仓库、不写 Issue。
- **`bilibiliparse`**：`/b站 BV1xx411c7mD` / `/b站 av170001`，从参数或视频链接提取 BV/av 号，调用公开 `x/web-interface/view` 读取标题、UP 主、播放量和点赞数。只读公开信息，不下载视频、不带登录 Cookie。
- **`warframeapi`**：`/warframe` / `/星际战甲`，读取 `api.warframestat.us/pc` 的地球、金星、火卫二周期；字段缺失时显示“未知”，不猜。
- **清单/入口**：三个目录各 `feature.json` + `index.ts`；`community.ts` 增加 import 与 `ROUTED`；`community_feature_files()` 从 100 个文件增到 106 个；`community_template_flow` 的包数断言从 50 改为 53；`manifest.rs` 生成的 `AGENTS.md` 从五十个包改为五十三个包。
- **边界**：这三个是“公开 HTTP API + 文本结果”，不是平台专有动作。图片/音频出站、需要 cookie 的 B 站私信/动态、B 站推送、Steam 账号数据、猫眼等仍不在本批；B 站用户卡和 Steam 商店搜索在 §17.22 补了公开只读部分。
- **验证说明**：本机当时仍缺 `link.exe`，Rust 测试与 clippy 没有补跑；Deno 用假 `ctx.http` 对三个包的 `onMessage` 做本地运行验证，覆盖成功结果、无参数和 API 错误分支，结果为 **3 passed**。另外用 PowerShell 直接探测三个公开端点，均返回 HTTP 200（B 站 `code=0`，GitHub 首条 `rust-lang/rust`，Warframe 三个周期字段存在）；这只证明域名可达和字段形状，不等于宿主权限链路与真实命令回复已验收，仍不能把假 HTTP 测试当成真实 API 可用。后续 §17.23 已复跑 Rust 测试。

### 17.22 四个公开只读 API 包：B 站用户卡、Steam 商店、游戏王卡查/卡价（2026-12-01）

这一批继续补“不需要私钥、只读、文本返回”的平台/内容 API；四个包都默认关闭，打开前必须把域名加进 `permissions.http`。

- **`bilibili`**：`/biliuser 2` / `/up主 2`，调用 `api.bilibili.com/x/web-interface/card` 读取公开用户卡昵称、UID、等级、粉丝/关注/投稿数和签名。不带登录 Cookie，不读私信、动态或会员隐私字段。
- **`steam`**：`/steam portal`，调用 `store.steampowered.com/api/storesearch` 搜索公开商店前 3 条，显示名称、人民币价格/折扣、平台和商店链接。不接 Steam Web API key，不读账号、在线状态或库存。
- **`ygocdb`**：`/查卡 青眼白龙`，调用 `db.ygoprodeck.com/api/v7/cardinfo.php` 按卡名查公开卡库第一条，显示类型、属性/种族、等级、ATK/DEF、系列和描述；不是完整卡组/规则引擎。
- **`ygotrade`**：`/查价 青眼白龙`，复用公开卡库的 `card_prices`，显示 TCGplayer/Cardmarket/eBay/Amazon/CoolStuffInc 参考价；价格只作参考，不是交易报价，不接交易平台。
- **清单/入口**：四个目录各 `feature.json` + `index.ts`；`community.ts` 增加 import 与 `ROUTED`；`community_feature_files()` 从 106 个文件增到 114 个；`community_template_flow` 的包数断言从 53 改为 57；`manifest.rs` 生成的 `AGENTS.md` 从五十三个包改为五十七个包。
- **边界**：这四包仍然不解决图片/音频出站、登录态、订阅 job 和平台事件；这些能力继续留在 Rust 宿主侧，不能因为“有 HTTP”就假装支持。
- **验证说明**：Deno 用假 `ctx.http` 覆盖四个包的成功结果、参数缺失和错误分支，结果为 **4 passed**；三个域名实际探测均返回 HTTP 200（B 站用户卡 `code=0`、Steam 搜索有结果、YGOPRODeck 有卡与价格字段）。当时 Rust 测试被本机 `link.exe` 缺失阻塞；后续 §17.23 已复跑通过。

### 17.23 两个公开只读 API 包与 B 站视频信息（2026-12-01）

这一批继续把“不需要私钥、只读、文本返回”的公开接口做成功能包；新包仍默认关闭，打开前必须把域名加进 `permissions.http`。

- **`bilibili` 扩展**：在原有 `/biliuser` 用户卡之外增加 `/bili视频 BV...` / `/bvid BV...`，调用公开 `x/web-interface/view` 读取标题、UP 主、播放/弹幕/点赞/投币/收藏/分享、时长、分区、发布日期、简介和链接；仍然不带登录 Cookie，不下载视频。
- **`minecraftobserver`**：`/mc play.hypixel.net` / `/mc 服务器状态 play.hypixel.net`，调用 `api.mcsrvstat.us/3/<host>` 读取在线状态、玩家数、版本/服务端和 MOTD；只查一次，不做订阅 job 或定时推送。
- **`movies`**：`/今日电影` / `/预售电影`，调用猫眼公开 `movieOnInfoList` / `comingList`，按评分与热度取前 5 条，显示片名、评分、类型、上映时间、主演和链接；不抓海报、不登录。
- **清单/入口**：新增两个目录各 `feature.json` + `index.ts`；`community.ts` 增加 import 与 `ROUTED`；`community_feature_files()` 从 114 个文件增到 118 个；`community_template_flow` 的包数断言从 57 改为 59；`manifest.rs` 生成的 `AGENTS.md` 从五十七个包改为五十九个包，并补 `m.maoyan.com` / `api.mcsrvstat.us` 的域名说明。
- **边界**：这三项仍然只覆盖公开文本信息；图片/音频出站、登录态、订阅 job 和平台事件没有因此变成可用。Minecraft 的“监控”只做到单次查询，电影只做到列表文本，均不伪装成原插件的完整能力。
- **验证说明**：Deno 用假 `ctx.http` 覆盖用户卡、视频、今日电影和 Minecraft 状态四条路径，结果为 **4 passed / 0 failed**；B 站视频、猫眼列表、mcsrvstat 三个公开端点实际探测均返回 HTTP 200。Rust 侧本轮已能正常链接：`cargo test -p hbot-code` **251 lib + 集成/文档测试全绿**，`cargo clippy -p hbot-code --all-targets -- -D warnings` 通过；但宿主权限链路下的真实平台命令回复仍未验收。

### 17.24 远程图片出站与 B 站封面（2026-12-01）

这一节补的是**宿主媒体边界**，不是又一个文本 API：此前 `ctx.sendImage` / `ctx.sendFile` 只接受项目根内相对路径，平台 API 返回的图片 URL 无法直接发出去。现在两条路都支持，且不把 URL 写进出站表。

- **`hbot-core`**：`AttachmentRequest.path` 允许 `http(s)://`，远程 URL 单独用 `MAX_ATTACHMENT_URL_BYTES = 4096`；本地路径仍是 512 字节、无 NUL、非绝对路径、无 `..`。`file://` / `ftp://` / `data:` 等其它 scheme 在形状闸就被拒绝，不会伪装成相对文件名。
- **`hbot-rpc` 的 `StoreSendQueue::resolve_remote_attachment`**：先读项目 `hbot.json` 的 `permissions.http`，与 `ctx.http` 共用 `hbot_code::permissions::authorize`；再用 `hbot_adapters::http::http_fetch_full` 下载（15 秒超时、5 MiB 上限、SSRF 守卫、不跟随 3xx）；`sendImage` 要求 `Content-Type: image/*` 且正文非空；最后写入 `std::env::temp_dir()` 的 `hbot-outbound-*` 临时文件，`AttachmentRef` 仍只存绝对路径。出站表、续发与 6 个平台适配器不需要认识 URL。由于 `SendQueue` 是同步接口，下载放在独立线程的 current-thread runtime 里执行，避免从 `spawn_blocking` 或同步上下文进入时嵌套 runtime。每次下载前清掉 24 小时前的同类临时文件。
- **新功能包 `bilicover`**：`/bili封面 BV...` 读取公开视频 `pic`，再交给 `ctx.sendImage`。默认关闭，除 `permissions.http` 允许 `api.bilibili.com` 与封面域名（当前 `i1.hdslb.com`，可写 `*.hdslb.com`）外，还要求 `hbot.json` 的 `capabilities.send`；不登录、不下载视频。
- **清单/入口**：新增 `bilicover` 目录的 `feature.json` + `index.ts`；`community.ts` 增加 import 与 `ROUTED`；`community_feature_files()` 从 118 个文件增到 120 个；`community_template_flow` 的包数断言从 59 改为 60；`manifest.rs` 生成的 `AGENTS.md` 从五十九个包改为六十个包，并补 `bilicover` 的 `capabilities.send` 与封面域名说明；三个示例项目的 `hbot.d.ts` 用 `cargo run -p xtask -- gen` 重新生成，`sendImage` / `sendFile` 的参数改为 `pathOrUrl`。
- **边界**：这不是“所有图片/音频 API 都通了”。该节记录时只覆盖 `sendImage` / `sendFile` 的公开 URL 下载，`AttachmentKind` 还只有 `image` / `file`、没有 `sendAudio`；不跟随重定向，需要跳转的图床会失败；QQ 官方接口仍没有媒体上传，附件在那边当时只能发正文。音频出站后来在 §17.27 补齐。
- **验证说明**：Deno 假 `ctx.http` / 假 `ctx.sendImage` 覆盖 `bilicover` 成功、缺 BV、API 错误三条路径，结果为 **3 passed / 0 failed**；`hbot-core --lib` **209 passed**；`hbot-rpc --test send_capability` 的 12 条常规用例通过；新增的 `a_remote_image_reaches_the_adapter` 以 `#[ignore]` 跑真实 B 站封面 URL，结果 **1 passed**（`image hbot-outbound-…jpg` 到达 local 适配器）。`cargo test -p hbot-cli --test examples` **3 passed**，`cargo run -p xtask -- gen --check` 确认 153 个 UI 契约文件与 3 个示例 `hbot.d.ts` 一致。

### 17.25 月幕 Galgame 公开档案（2026-12-02）

这一节补的是**需要 OAuth、但只读公开数据**的平台 API：月幕的公共接口也要先拿 `access_token`，不是无鉴权的裸 HTTP。凭据不写进功能包，改从 `ctx.feature.config('ymgal')` 读取。

- **`ymgal` 功能包**：`/galgame 近月少女的礼仪` / `/ymgal ...`。先用 `POST` 语义等价的 `GET /oauth/token?grant_type=client_credentials&...&scope=public` 拿 token，再查 `GET /open/archive/search-game?mode=list&pageNum=1&pageSize=3`，最后用第一条的 `gid` 查 `GET /open/archive?gid=...`。列表给品牌、发售日、中文版与 `mainImg`，详情给 `restricted`、`typeDesc` 和更完整的封面地址。
- **凭据边界**：只从功能配置读 `clientId` / `clientSecret`，缺任一项就回配置提示，不把月幕文档里的公共测试凭据硬编码进仓库；token 只在进程内缓存，key 含客户端 id 与 secret，配置变化会重新取。
- **限制级闸**：只有详情明确返回 `restricted === false` 才调用 `ctx.sendImage` 发封面；`restricted === true` 只回文字元数据并注明“含限制级发行版，不发送封面”；详情失败时同样不发图，并注明“限制级信息未确认”。这不是内容审核服务，只是不把未确认的封面直接发到群里。
- **清单/入口**：新增 `ymgal` 目录的 `feature.json` + `index.ts`；`community.ts` 增加 import 与 `ROUTED`；`community_feature_files()` 从 120 个文件增到 122 个；`community_template_flow` 的包数断言从 60 改为 61；`manifest.rs` 生成的 `AGENTS.md` 从六十个包改为六十一个包，并补 `ymgal` 的 OAuth 配置与域名说明。`docs/28` 的 `ymgal` 行从“需平台 API”改为“已落地（部分）”，统计变为 **已落地 57 / 可替代 15 / 需平台 API 27 / 不做 12**。
- **边界**：只做条目搜索与详情文本、非限制级封面；不做角色/人物批量展开、评分写入、收藏、登录态、图片墙或完整 Galgame 数据库镜像。月幕公共凭据有共享速率限制，功能包限流设为一会话每分钟 4 次、单用户每分钟 1 次。
- **验证说明**：Deno 假 `ctx.http` / 假 `ctx.sendImage` 覆盖三路：非限制级发封面、限制级只发文字、缺配置不发请求，结果为 **3 passed / 0 failed**。真实端到端探测确认 `GET /oauth/token` 返回 `access_token`，`mode=list` 返回 `data.result[].id/mainImg/orgName`，`GET /open/archive?gid=31147` 返回 `data.game.restricted === true` 与 `mainImg`；这说明“列表找条目、gid 查详情、restricted 决定是否发图”的链路与真实响应一致。Rust 侧 `hbot-code --lib` **251 passed**，`community_template_flow` **1 passed**，`manifest` 的 61 包断言通过。

### 17.26 原神玩家公开资料（Enka.Network，2026-12-02）

这一节补的是**无鉴权、公开只读、只返回文本摘要**的平台 API：Enka.Network 的角色橱窗接口。它不需要米游社登录，也不读取 Cookie；功能包只读公开的 `playerInfo` / `avatarInfoList`，不渲染完整面板图。

- **`kokomi` 功能包**：`/kokomi 100000001` / `/原神资料 100000001`。校验 6–12 位数字 UID 后请求 `GET https://enka.network/api/uid/<uid>`，显示昵称、UID、地区、冒险等阶、世界等级、成就数、深境螺旋层/间、展示角色数量和展示最高等级；签名截到 80 字。
- **错误分支**：404 回“没有找到这个 UID 的公开角色橱窗”；424 回维护提示；429 回限流提示；其他非 200 只回状态码，不把原始响应或堆栈发到群里。
- **能力边界**：`capabilities` 只有 `http`，没有 `send`；不生成面板图片，不解析圣遗物词条，不做角色名映射。默认关闭，打开前 `permissions.http` 允许 `enka.network`。限流设为一会话每分钟 4 次、单用户每分钟 1 次。
- **清单/入口**：新增 `kokomi` 目录的 `feature.json` + `index.ts`；`community.ts` 增加 import 与 `ROUTED`；`community_feature_files()` 从 122 个文件增到 124 个；`community_template_flow` 的包数断言从 61 改为 62，并新增 `/kokomi abc` 的用法断言；`manifest.rs` 生成的 `AGENTS.md` 从六十一个包改为六十二个包，并补 `kokomi` 的域名与“只读摘要”说明。`docs/28` 的 `kokomi` 行从“需平台 API”改为“已落地（部分）”，统计变为 **已落地 58 / 可替代 15 / 需平台 API 26 / 不做 12**。
- **验证说明**：Deno 假 `ctx.http` 覆盖成功摘要、404、非法 UID 三条路径，结果为 **3 passed / 0 failed**。真实 `http_fetch_full` 探测确认 `GET /api/uid/100000001` 返回 HTTP 200、含 `playerInfo` 且未截断；`GET /api/uid/843715177` 返回约 10,462 字节，含 8 个 `avatarInfoList` 角色，低于 `ctx.http` 默认 256 KiB 上限。该接口是公开第三方服务，不是米哈游官方 API，可用性随 Enka.Network 变化。

### 17.27 音频出站 `ctx.sendAudio`（2026-12-02）

这一节补 A 阶段的第一块宿主底座：`AttachmentKind` 不再只有 `image` / `file`，`ctx.sendAudio` 与 `sendImage` / `sendFile` 走同一条出站队列。它是**显式分类**，不按扩展名猜 MIME；没有音频转码、没有 TTS、没有语音识别。

- **契约**：`hbot-core` 的 `AttachmentKind` 新增 `Audio`，`as_str` / `parse` 用 `audio`；`AttachmentRequest` 的路径规则不变（项目根内相对路径或 `http(s)://`）。`sendAudio` 复用 `capabilities.send`，不另开 `capabilities.audio`。
- **远程闸**：`hbot-rpc` 的 `resolve_remote_attachment` 对 `Audio` 要求响应 `Content-Type: audio/*` 且正文非空；音频扩展名补齐 `mp3` / `m4a` / `ogg` / `wav` / `aac` / `flac` / `webm` / `amr`。仍然不跟随 3xx、不绕过 `permissions.http`、统一 5 MiB 上限。
- **TS 面**：`hbot.d.ts` 的 `MessageCtx`、模块顶层函数与默认导出都加了 `sendAudio`；`host_api` 的绑定表、`isolate/event.rs` 的 `ctx` 注入、`send_api` 的 `SEND_BINDING_KEYS` 同步更新，`cargo run -p xtask -- gen` 重新生成三个示例的 `hbot.d.ts`。
- **平台矩阵**：Telegram 用原生 `sendAudio`（字段 `audio`）；OneBot 用 `record` 段，`file` 仍是 `base64://`；Discord、飞书、企业微信、钉钉没有通用语音消息，按**文件**发出（飞书 `audio` 只收 `opus`，宿主没有转码器，不伪装）；webhook 的 `attachment.kind` 增加 `audio`；QQ 官方当时没有媒体上传，附件会明确报 `-32005 denied`，不再静默只发正文（P36/P37 已补群/单聊附件、频道文本、频道图片与入站附件元数据；频道音频/普通文件仍未做）。
- **边界**：不做语音格式转换、波形/时长解析、多附件、视频/表情分类；`sendAudio` 只保证“按音频分类入队”，对方能否直接播放取决于平台与文件容器（例如 OneBot 实现可能只接受 amr/silk）。
- **验证说明**：`hbot-core --lib` **209 passed**（`AttachmentKind` 往返含 `Audio`）；`hbot-code --lib` **252 passed**（新增 `send_audio` 槽位用例）；`hbot-adapters --lib` **126 passed**（新增 OneBot `record` 段用例）；`hbot-rpc --test send_capability` **13 passed / 1 ignored**（新增 `assets/voice.mp3` 到 local 适配器落 `[attachment] audio voice.mp3` 的端到端用例）。远程音频的 `Content-Type` 闸由同一函数实现，未单独跑公网音频 URL。

### 17.28 入站附件、`ctx.http` 与作业上下文（A 阶段底座，2026-12-02）

这一节把 A 阶段剩下的三块宿主底座补齐。三件事的共同点是**能力已经在宿主里，但没接到功能包手里**：入站媒体只进了 `payload`、`ctx.http` 只挂在模块级导出上、作业上下文没有 bot 身份。

- **入站附件 `ctx.attachments`**：`InboundAttachment` 从平台归一化层一路带到事件顶层，字段是 `kind`（`image` / `audio` / `file`）、`fileId`、`fileName`、`url`、`fileSize`、`width`、`height`，没有附件时是 `[]`。OneBot 从 `image` / `record` / `file` 段提取（图片带 `url` / 宽高 / 大小，录音带 `file_id`）；Telegram 从 `photo` 的最大档与 `document` 提取（只有 `file_id`，没有可下载 URL）。`hbot.d.ts` 新增 `InboundAttachment`，`MessageCtx.attachments` 与 `event_json` 的顶层字段由 `event_shape_dts` 对拍。
- **`ctx.http` 挂到消息事件**：`build_event` 现在和 `ctx.kv` / `ctx.device` 一样把 `__hbot.http` 挂到事件对象上。此前只有模块级 `http.get` 可用，而所有公开 API 功能包都按 `ctx.http.get` 写 —— 那条路径在运行时会 `Cannot read properties of undefined`。宿主 `http.get` 的第二个参数改为 `Opt<Value>`，因此 `ctx.http.get(url)` 的 `options` 可以省略；授权仍由每次调用的 `permissions.http` 判，未加宽任何域名。
- **作业上下文 `JobCtx.http` / `JobCtx.kv`**：`BotId` 从 `tick_jobs` 的 `dispatch_job_collecting` 一路传到 `Command::Job` → `run_job` → `invoke_job` → `build_job_event`；`state.set_current_bot(Some(bot_id), None)`，所以 `kv` 是**bot 级键空间**、不带会话。`http` 与消息事件共用项目 `permissions.http`。`history` 仍不挂（它需要 conversation），`device` / `jobs` / `feature` 同样不挂。
- **边界**：入站附件只转发平台明确给出的元数据，宿主不下载字节、不猜 MIME；`url` 可能过期，Telegram 只有 `file_id`，识图包要拿字节仍得走平台 `getFile` 或后续的媒体下载 API。作业的 `kv` 没有会话维度，不能拿它存“某个群的最后一条消息”；`history` 在作业里依旧不可用。
- **验证说明**：`hbot-code --lib` **252 passed**（`MessageCtx` / `JobCtx` 的 drift 检查同步通过）；`hbot-rpc --test jobs_capability` **10 passed**（新增 `a_job_context_carries_bot_kv_and_project_scoped_http`：作业里 `ctx.kv` 写读成功、`ctx.http.get` 在空 `permissions.http` 下报 `HBOT_HTTP_DENIED`）；`hbot-rpc --test http_get_runtime` **7 passed**（新增 `the_message_context_http_surface_reaches_the_same_transport`：`ctx.http.get(url)` 不传 options 真连回环）；`hbot-rpc --test event_shape_dts` **2 passed**；`cargo run -p xtask -- gen` 生成 153 个 UI 契约文件与三个示例的 `hbot.d.ts`，`gen --check` 全绿。

### 17.29 第一个公开只读媒体包：合成 emoji（B 阶段，2026-12-02）

B 阶段先挑一个不依赖登录态、不要求音频、也不下载字节的公开只读能力：Google Emoji Kitchen 的合成图。它是 A 阶段 `sendImage` 远程附件路径的第二个真实用法（第一个是 `bilicover`）。

- **数据源实测**：`https://www.gstatic.com/android/keyboard/emojikitchen/20201001/u1f600/u1f600_u1f60d.png` 返回 `200 image/png`；反向的 `u1f60d/u1f60d_u1f600.png` 实测失败。因此包内保留“正向 → 反向”两次尝试，任一成功即返回，两个方向都失败就沉默，不把“这个组合没有合成图”误报成宿主故障。
- **包的行为**：只接受恰好两个 Unicode code point 的消息；两个 emoji 都在内置版本表里才生成 URL。表收录约 150 个常见 emoji，版本大多是 `20201001`。图片 URL 交给 `ctx.sendImage(ctx.conversationId, url)`，由宿主按 `permissions.http` 下载并校验 `image/*`；功能包不下载、不缓存、不拼字节。
- **配置与边界**：默认关闭；`capabilities` 只有 `send`，因为包本身不调用 `ctx.http`；远程下载仍要求 `permissions.http` 允许 `www.gstatic.com`。两条配置都缺时，如果错误是 `HBOT_SEND_NOT_DECLARED` / `HBOT_HTTP_DENIED` / 含 `permissions.http`，只回复一次配置提示；404 或没有合成图则沉默，避免两 emoji 消息刷屏。
- **清单与入口**：新增 `templates/features/emojimix/{feature.json,index.ts}`；`community.ts` 的 `ALWAYS` 加入 `emojimix`；`community_feature_files()` 从 124 个文件增到 126 个；`community_template_flow` 的包数断言从 62 改为 63；`manifest.rs` 生成文案与期望包列表同步为六十三个。
- **验证说明**：Deno 2.9.8 `deno check` 通过（桩只声明 `FeatureModule` / `MessageCtx` / `reply`，用于语法与导出检查）；`cargo test -p hbot-code --test community_template_flow` **1 passed**；`cargo test -p hbot-code --lib` **252 passed**。`docs/28` 的 `emojimix` 行从“需平台 API”改为“已落地（部分）”，统计变为 **已落地 59 / 可替代 15 / 需平台 API 25 / 不做 12**，总行数仍 111。
- **边界**：Emoji Kitchen 的版本/组合表不是全量；没有表内组合时不会“猜”URL。图片版权与可用性归 Google；宿主只做一次远程 GET，不跟随重定向、不转码、不压缩。

### 17.30 动漫截图搜番：trace.moe 公开接口（B 阶段，2026-12-02）

`tracemoe` 是 B 阶段第二个公开只读包，也是第一个**消费入站附件**的包：它不下载图片字节，只把图片 URL 交给 trace.moe，拿回作品、集数、时间点与预览图。

- **数据源实测**：`https://api.trace.moe/search?anilistInfo&url=<encoded>` 返回 `200 application/json`；用 Emoji Kitchen 图测试时返回 10 条结果、`quota=100`、`quotaUsed=11`，最高相似度约 0.64。JSON 约 24 KB，低于 `ctx.http` 默认 256 KiB。预览图 `https://api.trace.moe/image/<id>` 返回 `200 image/jpeg`，可走现有远程图片出站。
- **包的行为**：优先读 `ctx.command.args` 里的 `http(s)` 直链；没有命令时从 `ctx.attachments` 找第一个 `kind === 'image'` 且有 `url` 的附件。结果只取 `similarity >= 0.7` 且 `anilist.isAdult !== true` 的第一条，显示中文名/原名、集数、`mm:ss` 时间点和相似度；有 `image` 时再 `ctx.sendImage` 发预览图。低于阈值、没有结果、服务错误都只在显式命令时回一句话，被动图片消息保持沉默，避免群里每张图都刷屏。
- **配置与边界**：默认关闭；`commands` 是 `搜番` / `tracemoe`；`capabilities` 为 `http` + `send`；`permissions.http` 需要允许 `api.trace.moe`。Telegram 入站只有 `file_id`，没有可下载 URL，所以显式命令会提示“用 /搜番 <图片直链>”；OneBot 的图片段通常带 `url`，可以直接用。`trace.moe` 的免费额度是公开配额，包内限流 4 次/分钟、1 次/用户/分钟，不保证服务方长期可用。
- **入口修正**：`community.ts` 原先在 `ctx.text` 为空时直接 return，纯图片消息根本到不了功能包；现在改为“文本为空且没有附件”才 return，`tracemoe` 才可能看到图片。命令分支不变，`ALWAYS` 加入 `tracemoe`。
- **清单与入口**：新增 `templates/features/tracemoe/{feature.json,index.ts}`；`community_feature_files()` 从 126 个文件增到 128 个；`community_template_flow` 的包数断言从 63 改为 64；`manifest.rs` 生成文案与期望包列表同步为六十四个。
- **验证说明**：Deno 2.9.8 `deno check` 通过；`cargo test -p hbot-code` 全绿（lib **252 passed**，`community_template_flow` / `chat_template_flow` / `game_template_flow` / `workflow_template_flow` 各 **1 passed**，其余集成套件通过）。`docs/28` 的 `tracemoe` 行从“需平台 API”改为“已落地（部分）”，统计变为 **已落地 60 / 可替代 15 / 需平台 API 24 / 不做 12**。
- **边界**：只支持公开可访问的图片 URL；不代理下载、不转 base64、不绕 Referer 限制。识别结果是 trace.moe 的公开数据，不是本站模型；相似度阈值与成人内容过滤是最小保护，不替代内容审核。


### 17.31 一次补齐 24 个“需平台 API”功能包（2026-12-02）

把 `docs/28` 里最后 24 个标为“需平台 API”的条目全部落成项目内 TypeScript 功能包，同时补两项宿主能力，避免为了几个包去引 Go/OneBot 运行时。

- **宿主能力 `ctx.http.post`**：`HttpTransport` 增加 `post`，`HttpPostRequest` 带 `headers` / `body` / `content_type` / `timeout` / `max_bytes`；`HttpConfig::post` 复用 GET 的授权顺序（只读档先拒、`permissions.http` 判域名、头与正文校验、超时与大小上限），默认 `Content-Type: application/x-www-form-urlencoded`，正文上限 1 MiB，响应上限 8 MiB。`ctx.http.get` 同时支持 `maxBytes`，给 `jandan` 的 2 MB 页面、`qzone` 的 1 MB feed 这类响应留空间。
- **宿主能力 `ctx.files.writeBytes`**：`FileStore` 增加 `write_bytes`，`ProjectFiles` 按项目记账后直接写字节，单次上限 1 MiB；JS 面收 base64，宿主解码后落盘。这是 `midicreate` 能生成标准 `.mid` 的前提，文本写会在 NUL 处截断。
- **纯本地 7 个**：`wtf`（今日签）、`novel`（6 段公版小说开头）、`pig`（ASCII 图案）、`event`（会话级本地提醒）、`font`（placehold.co 占位图）、`gif`（cataas 随机猫 GIF）、`midicreate`（本地 SMF 字节 + `writeBytes` + `sendFile`）。
- **TTS / 语音 4 个**：`ahsai`、`alipayvoice`、`jptingroom`、`airecord`，统一走 Google Translate TTS 公开端点 + `ctx.sendAudio`；`airecord` 先用 `ctx.ai.complete` 生成 60 字内短回复。
- **公开只读 API / 页面 10 个**：`hs`（暴雪官网公开卡牌库）、`guessmusic`（iTunes `previewUrl`）、`animetrace`（POST 识图）、`danbooru`（nekos.best SFW）、`jandan`（煎蛋公开原图）、`saucenao`、`bilibilipush`、`wantquotes`、`aiimage`（Pollinations）、`shindan`（可配置端点 + 本地兜底）。
- **需用户自备凭据/端点 3 个**：`baiduaudit`（百度 `apiKey`/`secretKey`）、`realcugan`（自建超分端点）、`qzone`（自备 `feedUrl`）；没有配置时明确提示，不假装可用。
- **接线**：24 个包全部 `defaultEnabled:false`，`community.ts` 增加 24 个 import 并加入 `ROUTED`；`community_feature_files()` 从 128 个文件增到 176 个；`community_template_flow` 的包数断言从 64 改为 88；`MAX_FEATURES` 从 64 改为 128。
- **验证说明**：`cargo test -p hbot-code` 全绿（`community_template_flow` 通过 88 包编译/加载）；`cargo test -p hbot-rpc` 全绿，其中 `http_get_runtime` 8 passed、`files_capability` 16 passed；`cargo clippy -p hbot-code -p hbot-rpc -p hbot-core --all-targets -- -D warnings` 通过；`cargo fmt --all` 已执行；Deno 2.9.8 `deno check` 对 24 个包通过；`cargo run -p xtask -- gen` 生成 153 个文件与 3 个示例 `hbot.d.ts`，`gen --check` 全绿。真实上游 smoke：`hs` 的 `/en-us/api/cards?name=火球术` 返回 1,476 字节、约 745 ms；`danbooru` 的 `nekos.best/api/v2/neko` 返回 200 JSON，图片 200 `image/png`、1,538,320 字节；`jandan` 页面 200、71,994 字节，解析出的 `img.wangmoyu.com` 原图 200 `image/jpeg`、2,062,109 字节。
- **边界**：`hs` 固定走 `hearthstone.blizzard.com/en-us/api/cards`，因为无 UA 的 `/api/cards` 会 307，而宿主不跟随重定向；只按卡名搜索、不搜描述；`guessmusic` 的 iTunes `previewUrl` 已实测返回 `audio/x-m4p`（约 977 KB），但未做真实平台播放验收；`event` 不接平台入群/邀请事件；`danbooru` 改用 `nekos.best` 的 SFW 端点，因为 Konachan 对非浏览器客户端返回 403 Cloudflare 挑战；`danbooru` / `jandan` 只做 safe/general 内容，不做成人分级；`realcugan` / `shindan` / `qzone` 的端点契约是项目约定，必须用户配置后才可真实调用；Google TTS、Pollinations、nekos.best、煎蛋等公开服务的可用性与条款不归本项目控制。

### 17.32 项目功能包目录与会话覆盖分层（2026-12-02）

这轮修的是信息架构：88 个项目功能包不再挂在“会话 / 功能包”下。**定义属于项目，会话只保存覆盖**。

- **契约**：新增只读 DTO `ProjectFeatureView`（`id` / `name` / `description` / `defaultEnabled` / `commands` / `capabilities` / `manifestPath` / `sourcePath`）和 wire 命令 `project_features`。它不依赖 bot / conversation，只读当前项目 `src/features/*/feature.json`；项目没有 `src/features/` 返回空数组，坏清单按 `-32002` 拒绝。
- **删除覆盖**：新增 `bot_feature_reset { botId, conversationId, featureId }`，删除 `(bot_id, conversation_id, feature_id)` 覆盖行并返回完整 `FeatureView[]`；覆盖不存在时幂等成功，功能包 id 必须仍存在于项目清单。
- **存储**：`StoreOp::DeleteBotFeature` → `Store::delete_bot_feature` → `repositories::feature::delete`，按三元组 `DELETE FROM bot_features`；读取当时合成“清单默认 + 会话覆盖”，`updatedAt === null` 表示没有覆盖。§17.33 已扩成“本会话 > Bot 默认 > 清单”三层。
- **UI**：能力面第 5 个页签「项目功能包」显示 `88 / 88`、默认启用数、命令、依赖能力和 `src/features/<id>/index.ts` / `feature.json`；长描述收两行、悬停看全文，源路径落在同一条目内。会话页面板改名为「本会话覆盖」，只列 `updatedAt !== null` 的行，其余收进「跟随项目默认（N 个）」折叠；每个覆盖有「恢复项目默认」，每个继承项有「改为覆盖」。§17.33 把继承折叠拆成 Bot 默认与清单默认两组。
- **边界（当时）**：没有 Bot / 项目级默认值（方案 B 未做）；`project_features` 只是只读目录，不执行、不启用功能包；`defaultEnabled` 只影响新会话，已有会话的实际开关仍看 `bot_features`。项目功能包是 C8 项目级玩法模块，不是宿主运行时插件。§17.33 已补 Bot 级默认；项目级共享默认仍未做。
- **验证**：`cargo test -p hbot-rpc` 549 passed，集成与 doctest 0 failed；`cargo test -p hbot-store` 123 passed；`cargo fmt --all -- --check`、`cargo run -p xtask -- gen --check`（154 个 TS + 3 个示例 `hbot.d.ts`）通过；`pnpm check` 95 文件 / 1057 tests、`vite build`、`check:budget`（entry 349,821 B；首屏 JS 390,652 B / gzip 124,955 B；CSS 59,279 B）与 `check:no-any` 全过；`hbot.exe` / `hbot-desktop.exe` 已重建，真实桌面窗口验收了「项目功能包」页签、88 个继承项与「改为覆盖」按钮；并在真实 UI 里把 `ahsai` 改为覆盖，继承数从 88 变 87、出现「恢复项目默认」行，再点恢复回到「全部跟随项目默认（88 个）」。

### 17.33 Bot 默认层：跨会话共享（2026-12-02）

方案 B 补上功能包的第二层：**本会话覆盖 > Bot 默认 > 项目清单默认**。Bot 默认属于当前 Bot，同一 Bot 的所有会话共享；不同 Bot 可以有不同的默认开关与配置，项目清单仍是最终兜底。

- **契约**：`FeatureView` 增 `botEnabled` / `botUpdatedAt`，分别表示 Bot 默认层的开关与写入时间；新增 `FeatureDefaultView`（`id` / `name` / `description` / `defaultEnabled` / `commands` / `capabilities` / `enabled` / `config` / `updatedAt`）。新 wire 命令 `bot_feature_defaults { botId }` / `bot_feature_default_set { botId, featureId, enabled, config }` / `bot_feature_default_reset { botId, featureId }`。
- **存储**：`0016_bot_feature_defaults.sql` 建 `bot_feature_defaults`，主键 `(bot_id, feature_id)`，字段 `enabled` / `config_json` / `updated_at`，bot 删除级联。`Store::list_bot_feature_defaults` / `set_bot_feature_default` / `delete_bot_feature_default` 与 `bot_features` 走同一条 db 线程。
- **解析顺序**：`feature_views` 同时读会话行与 Bot 默认行，按会话 > Bot > 清单合成；`enabled` 与 `config` 同序。运行时 `merge_feature_states(registry, session_rows, default_rows)` 复用同一顺序；坏配置跳过该层，孤儿行忽略。
- **写语义**：会话 `bot_feature_set` 的 `config: null` 保留已有会话配置；没有会话行时从 Bot 默认配置播种，Bot 也没有配置时写 `{}`，避免只切开关丢掉 Bot 配置。`bot_feature_reset` 删除会话覆盖后回落到 Bot 默认；`bot_feature_default_reset` 删除 Bot 默认后回落到清单 `defaultEnabled` / `{}`。两个删除都幂等，功能包 id 必须仍在项目清单里。
- **UI**：能力面新增第 3 个页签「Bot 默认」，显示 88 / 88、已改默认数、搜索、只看已改默认、开关、配置编辑与「恢复清单默认」；未改默认的行标「跟随清单」，改过的行标「Bot 默认」。会话页的「本会话覆盖」仍只列 `updatedAt !== null`，其余按 `botUpdatedAt` 分成「跟随 Bot 默认（N 个）」与「跟随清单默认（N 个）」；继承项显示当前生效开关，点「改为覆盖」写入的是 `feature.enabled`，不再回落到 `defaultEnabled`。
- **验证**：`cargo test -p hbot-store --lib` 124 passed（含 `bot_feature_defaults_are_scoped_to_bot`）；`cargo test -p hbot-rpc --lib` 551 passed（含 `bot_feature_defaults_are_shared_and_session_overrides_fall_back` 与 `bot_feature_default_set_rejects_unknown_features_and_non_object_config`）；`cargo fmt --all -- --check`、`cargo run -p xtask -- gen --check`（155 个 TS + 3 个示例 `hbot.d.ts`）通过；`pnpm check` 95 文件 / 1058 tests、`vite build`、`check:budget`（entry 349,870 B；首屏 JS 390,601 B / gzip 124,861 B；CSS 59,279 B）与 `check:no-any` 全过；`hbot.exe` / `hbot-desktop.exe` 已重建。真实桌面验收了「Bot 默认」页签 88 / 88、已改默认 0；把 `ahsai` 的 Bot 默认关掉后行标变「Bot 默认」、计数变 1，再点「恢复清单默认」回到「跟随清单」与 0，状态已还原。
- **边界**：Bot 默认不是项目级共享默认；同一项目内多个 Bot 各自维护默认。项目级共享若以后需要，要另加 project 层或迁移 key。真实桌面本次没有可用的渠道会话，因此「跟随 Bot 默认 / 跟随清单默认」的会话分组由 `conversation-features.test.tsx` 覆盖，未在真实窗口里点开验证。

### 17.34 巡检通知投递记录与 Web 事件消费（2026-12-04）

这一节把巡检自动恢复的“通知”从恢复行上的一个布尔拆成独立事实：**恢复是否成功**和**通知有没有送出去**分开记。之前 `inspection_recoveries.notified` 直接等于 `settings.notify`，即使 Web 没连、事件被广播总线丢掉，也会写成“已投递”。

- **存储**：新增 `0017_inspection_notifications.sql`，表 `inspection_notifications` 字段为 `id / project_id / bot_id / recovery_id / attempted_at / attempt / outcome / channel / state / error`，按 `(project_id, attempted_at DESC)` 建索引。`hbot-store` 增加 `InspectionNotification` / `NewInspectionNotification`、`insert_inspection_notification`、`list_inspection_notifications`，与恢复表共用 db 线程；通知 id 为 `<recovery_id>:in_app`，一条恢复最多一条站内通知。
- **投递判定**：`run_inspection_tick_once` 先算 `recovery_id`，再调用 `EventBus::send`；返回订阅者数 `> 0` 才算 `delivered`，返回 0 记 `failed`，错误为“没有事件订阅者（Web 未连接）”。恢复行的 `notified` 同步改成“事件真的被总线接收”，不再回显配置开关。`notify=false` 时不发事件、不写通知表，恢复行仍是 `notified=false`。
- **快照**：`InspectionSnapshot.notifications` 输出最近 50 条 `InspectionNotificationView`（`botId / name / recoveryId / attemptedAt / attempt / outcome / channel / state / error`），Bot 名从当前列表取，Bot 已删则退回 id；契约根清单与 `xtask gen` 同步生成 `InspectionNotificationView.ts`。
- **Web 消费**：`run-store` 新增 `inspectionNotice` 投影，`inspection.notice` 到达时按当前 Bot 列表补 `botName`、生成单调递增 `id`；切换项目清空，当前列表已加载但找不到该 Bot 的迟到事件不接收。状态栏对任意页面弹一次“巡检自动恢复：<Bot> 第 N 次已拉起/拉起失败”；巡检页显示最近一条通知，并在新通知到达时立即回读快照，不等 5 秒轮询。
- **UI**：巡检页新增「通知投递记录」表，列时间 / Bot / 第几次 / 恢复结果 / 渠道 / 投递状态 / 原因；`delivered` 显示“已推送”、`failed` 显示“未送达”。空态明确写“只记开启站内通知后的真实发送”，避免把配置开关当成送达。
- **边界**：`delivered` 只表示事件总线当时至少有一个订阅者，不代表用户已读；Web 连接慢/断线导致的丢包仍可能发生在“已推送”之后。通知渠道当前只有 `in_app`，没有邮件/Webhook/IM 外发；恢复行 `notified` 的语义变更会让旧历史里由旧版本写入的 `true` 继续显示“已投递”，不做回溯修正。
- **验证**：`hbot-store` 新增通知记录回环 + 重开测试；`hbot-rpc --test bot_runtime` 覆盖“有订阅者 = delivered”“无订阅者 = failed 且恢复行 notified=false”两条真实 tick 路径；`commands` 的 `InspectionSnapshot` 键集测试补 `notifications` 与 `InspectionNotificationView` 精确键集。Web 的 `run-store` 事件投影、巡检页通知表/最近通知、状态栏提示均有单测；全量闸门见本节交付记录。

### 17.35 正式会话的备选开场白选择（2026-12-04）

这一节补的是“角色卡已经有 `alternate_greetings`，但新建正式会话只会写 `first_mes`”的缺口。角色卡编辑器和摘要早就认识备选开场白，缺的是会话创建入口。

- **契约**：`bot_session_create` 新增可选 `greeting`。`None` = 沿用 `first_mes`；空串 = 明确建空白会话；非空文本必须逐字命中当前角色卡的 `first_mes` 或某条非空 `alternate_greetings`。这样旧调用方不传字段仍保持原行为，同时不会把任意文本伪装成角色卡开场白。
- **后端**：`bot_session::select_greeting` 在加载完角色卡后做选择与 `Assistant` 正则改写；命中 `first_mes` 记 `source=first_mes` / `model=roleplay:first_mes`，命中备选记 `source=alternate_greeting` / `model=roleplay:alternate_greeting`。没有角色卡时只允许缺省或空串；传了卡外文本返回 `-32002`，不落半份会话。
- **Web**：正式会话面板点“新对话”时先读 `bot_roleplay` 的 `cardEdit`。只有一张默认开场白时仍是一键新建；存在备选开场白时展开“选择开场白”，列出默认 / 各条备选 / 空白对话 / 取消。选中后把原文交给后端校验，不把预览文本直接当权威结果。
- **展示**：会话轮次的来源标记新增“角色卡备选开场白”；空串建出的会话没有任何 assistant 轮次，不会偷偷回落到 `first_mes`。
- **边界**：选择器只覆盖当前角色卡的已有开场白，不支持临时输入自定义开场白；它只影响新建会话，不改角色卡，也不做 swipe / 分支。
- **验证**：`hbot-rpc` 新增备选开场白、卡外文本拒绝、空串空白会话三条真实 `command_create` 测试；`hbot-web` 新增选择器、空白对话、无备选一键新建三条组件测试。全量复跑：`cargo test --workspace --tests` 130 targets / 2,600 passed / 31 ignored / 0 failed；`cargo clippy --workspace --all-targets -- -D warnings`、`cargo fmt --all -- --check`、`cargo run -p xtask -- gen --check`（161 文件 + 3 示例）、`cargo run -p xtask -- deps`（0 违规）通过；Web `pnpm check` 107 文件 / 1,135 passed，首屏 JS 394,803 / 400,000 B，gzip 125,412 / 130,000 B，CSS 89,966 / 94,000 B。
- **真实桌面验收**：本机 Tauri WebView2 打开 `ai-companion` 临时项目，角色卡含 1 条默认 + 2 条备选。点“新对话”出现三选一与“空白对话”；选备选二后会话 JSON 落 `turns[0].source = alternate_greeting`、`model = roleplay:alternate_greeting`；空白对话落 `turns: []`，没有回落到 `first_mes`。截图与临时项目在 `audit/ui-19/`（`/audit/` 已被 gitignore）。

### 17.36 正式会话记录平台身份与真实收发（2026-12-04）

这一节补的是“正式会话有正文，但不知道是谁在哪个平台会话里说的”。平台消息此前只进 `.hbot/hbot.db` 的 `inbound` / `outbound`，正式会话文件里的 turn 没有 `senderId`，摘要也没有会话来源，多平台用户无法区分。

- **契约**：`BotSessionOrigin { platform, kind, conversationId }`；`BotSessionSummary.origin` / `BotSessionView.origin` 可选，`BotSessionTurn.senderId` 可选。旧 v1 会话文件没有新字段仍按本地会话读取，不升版本。
- **写入端口**：`hbot-bot` 新增 `SessionJournal` trait，`SupervisorDeps.journal` 注入 `PlatformSessionJournal`。入站只在 `inbound` 去重返回 `New` 后、入队前写；重复投递不重复写，日记失败只 `warn`，不阻断入队。出站只在适配器发送成功且 `mark_outbound_sent` 成功后写；失败、重试、死信都不写“已回复”。
- **会话形状**：一份平台会话一份正式会话文件，按 `ConversationRef.external_id` 找，不按用户拆；群聊所有成员进同一份，每条 user 轮带自己的 `senderId`。入站轮 `source=platform_user`，出站轮 `source=platform_reply`、`model=null`。
- **标题**：优先平台会话 `title`；没有就用 `<platform> · <external_id>`，按空白折叠后截 60 字。
- **只读边界**：`bot_session_chat` / `bot_session_regenerate` 对带 `origin` 的会话返回 `-32002`，文案“这是平台会话，由 runtime 自动记录；请在平台或渠道会话里回复，不能从本地试聊继续”。重命名 / 删除仍是本地管理操作。
- **Web**：会话下拉给平台会话追加 `· 私聊 / 群聊 / 频道`；头部显示平台与会话 ID；user 轮显示“平台用户 <senderId>”，assistant 轮显示“平台回复”；输入区替换为只读提示，重新生成禁用。从“渠道会话”切回“本地试聊”时重读会话列表，运行中新建的平台会话不需要刷新整页。
- **边界**：只记录有 `payload.text` 的入站 / 出站；图片、文件、语音等非文本消息暂不建正文轮，也不写占位。平台日记用独立 `write_lock` 串行“读文件 → 追加 → 写回”，避免同一 Bot 的入站与出站并发时丢轮次；这是进程内锁，不跨多个 runtime 进程。崩溃窗口落在 `admit` 成功与 journal 写入之间时，消息会重放但没有日记。
- **验证**：`cargo check -p hbot-contract -p hbot-bot -p hbot-rpc` 通过；`cargo test -p hbot-rpc --lib bot_session::tests` 8/8，含 `platform_journal_keeps_one_session_per_conversation_and_sender_per_turn` 与 `platform_journal_serializes_concurrent_read_modify_write`；`cargo test --workspace --tests`、`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo run -p xtask -- gen --check`（162 文件 + 3 示例）、`cargo run -p xtask -- deps`（0 违规）通过；Web `pnpm check` 全过（107 文件 / 1,136 passed；首屏 JS 394,803 / 400,000 B，gzip 125,406 / 130,000 B，CSS 89,966 / 94,000 B）。
- **真实桌面验收**：Tauri WebView2 打开 `audit/ui-19/project`，启动 `local` 平台 Bot，在“渠道会话”注入 `/设定 开启`；运行目录新增 `.hbot/bot_sessions/<bot>/1d11e83d-….json`，`origin = { platform: "local", kind: "private", conversationId: "local:default" }`，user 轮 `source=platform_user` / `senderId=inject`，assistant 轮 `source=platform_reply` / `model=null`，正文为“已开启本会话的陪伴回复。发 /设定 关闭 可以停。”。切回“本地试聊”并选中 `local · local:default` 后，头部显示平台会话来源，user 轮显示“平台用户 inject”，assistant 轮显示“平台回复”，输入框不存在且“重新生成”禁用。截图：`audit/ui-19/p31-live-injected.png`、`audit/ui-19/p31-platform-session.png`。

### 17.37 文件永久删除与两档删除入口（2026-12-04）

这一节补的是 `file_delete { toTrash: false }` 长期返回 `-32006 尚未实现` 的缺口。命令契约早就把 `toTrash` 定义成“回收站 / 永久删除”两档，Web 侧却只敢发 `true`，Explorer 弹窗还明确写“永久删除尚未实现”。

- **Workspace**：新增 `Workspace::delete_permanent(rel)`。它复用 `resolve_entry` 的同一套路径守卫（拒绝绝对路径、`..`、`.git/`、`.hbot/`、根目录、符号链接逃逸），目录走 `remove_dir_all`，文件/符号链接走 `remove_file`；符号链接只删链接本身，不跟随目标。
- **RPC**：`file_delete` 的 `to_trash=false` 改走 `delete_permanent`，成功后照常 `files.forget` 并发 `ProjectChanged { kind: Deleted }`；不再在命令层用 `std::fs` 绕过守卫，也不假装成功。
- **Web**：删除弹窗同时提供“移入回收站”和“永久删除”。永久删除是危险按钮，第一次点击只把文案切成“确认永久删除”，第二次才发 `toTrash=false`；默认回车仍走回收站。`file-api.deleteFile(path, permanent)` 统一收口两档。
- **样式修复**：Explorer 在代码子工作区里原先没有加载 `command-palette.css`，删除弹窗会掉进左侧栏、被视口裁掉。现在 `explorer-view.tsx` 显式引入该样式，弹窗回到居中遮罩层；实测 520×147.9，顶部 y=98.4。
- **测试**：`hbot-workspace` 新增文件/目录删除、根目录与 `.hbot/` 拒绝、缺失路径、符号链接不跟随 2 条（本机没有创建符号链接权限，符号链接用例自动跳过；有权限的环境会实跑）；`hbot-rpc` 把“未实现”断言改成“真的删掉并只发一次 Deleted”；Explorer 组件测试新增“永久删除需二次确认”，并保留“默认只发 toTrash=true”。
- **闸门**：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --tests`（2,604 passed）、`cargo run -p xtask -- gen --check`（162 文件 + 3 示例）、`cargo run -p xtask -- deps`（0 违规）通过；Web `pnpm check` 全过（107 文件 / 1,137 passed，首屏 JS 394,806 / 400,000 B，gzip 125,407 / 130,000 B，CSS 89,966 / 94,000 B）。
- **真实桌面验收**：Tauri WebView2 打开 `audit/ui-19/project`，在代码工作区新建 `p32-delete-me.txt`，删除弹窗点“永久删除”→“确认永久删除”；文件从磁盘消失，`.hbot/trash` 没有副本。另建 `p32-trash-me.txt` 走“移入回收站”，源文件消失，`.hbot/trash/1796362516540-p32-trash-me.txt` 保留副本。截图：`audit/ui-19/p32-delete-dialog-fixed.png`、`audit/ui-19/p32-delete-armed.png`、`audit/ui-19/p32-deleted.png`、`audit/ui-19/p32-trash-done.png`。

### 17.38 OneBot 群事件底座与 admin 自动欢迎（2026-12-04）

17.37 之后的后台缺口是“只有消息、没有群事件”：OneBot 的 `notice` / `request` 在 `classify_frame` 里被当成 `Ignored`，所以欢迎语、入群验证、自动撤回、戳一戳回应都只能停在平台文档里。这一节把群事件接进既有入站管道，不新开第二条执行链路。

- **归一化契约**：`NormalizedInbound` 新增 `event_type` / `target_id` / `operator_id`，事件类型常量是 `message` / `member_joined` / `member_left` / `join_request` / `poked` / `message_recalled`。普通消息的 `event_type` 仍是 `None`，序列化到 payload 时写 `eventType: "message"`，旧载荷缺字段也按消息处理。`payload_json` 还会写 `actorId`（事件主体）、`targetId`、`operatorId`；前者普通消息等于 `sender_id`。
- **OneBot 事件源**：`classify_frame` 把 `post_type=notice/request` 交给 `normalize_event`，不发进消息归一化。v1 支持 `group_increase`、`group_decrease`、`group_recall`、`notify.poke`、`request.group`；入群申请附言进 `text`（截 500 字符），撤回事件把被撤回的 `message_id` 放进 `targetId`。私有 poke、好友申请、群邀请、其它 notice 仍然 `Ignored`，不拖垮连接。
- **幂等键**：群事件没有平台消息 ID，用整条原始 JSON 做指纹，生成 `onebot-event-<hash>`。同一事件重投递是同一份 JSON，键稳定；也与数字形态的真 `message_id` 不会撞。
- **运行时上下文**：`event_json` 在 `MessageCtx` 上摊平 `eventType` / `actorId` / `targetId` / `operatorId`；生产与 `hbot-cli replay` 共用这一个拼装点。群事件没有可引用的平台消息 id，`ctx.reply` 走主动发送，`reply_to` 为 `None`。
- **opt-in**：项目必须写 `defineBot({ groupEvents: true })` 才会收到非消息事件，缺省 `false`。这不是多余开关：适配器以前从不上报 notice，老 handler 里一句无条件的 `ctx.reply('收到')` 不能因为底座升级突然对每次戳一戳、入群、撤回都说话。社区 preset 的生成模板在 `always` 含 `admin` 时写 `true`；客服/陪伴/直播等 preset 不写，保持只收消息。
- **preset 路由**：主模板先判断 `eventType`，群事件不按“空文本无附件”提前返回，继续交给 `ALWAYS` 功能包；普通消息才保留原有空文本短路。`community-core` / `community-moderation-core` 把 `admin` 加进 `always`，否则 `/设置欢迎` 的路由包不会收到没有命令文本的入群事件。
- **admin 功能包**：`member_joined` 读本会话 KV 的欢迎语（默认 `欢迎加入，先看 /规则；有问题发 /反馈。`），支持 `{user}` / `{name}` 占位；`join_request` 回配置里的验证说明并把申请附言记进管理日志；`message_recalled` / `member_left` / `poked` 只记日志，不自动踢人、不自动批准、不自动回戳。`/欢迎`、`/验证`、`/设置欢迎`、`/管理日志`、`/活跃` 仍在普通消息命令路径。
- **测试**：`hbot-adapters` 覆盖 5 类事件的字段映射、私有 poke/未知 notice 被忽略、群事件指纹稳定；`hbot-bot` 覆盖事件 JSON 与 `eventType` 默认值；`hbot-rpc` 新增 `group_event_reaches_the_handler_and_can_reply`（fake adapter 走完整 supervisor/sandbox）和 `group_events_are_opt_in_for_existing_handlers`（未 opt-in 的 handler 800ms 内不产生出站）；`hbot-code` 的社区模板测试验证 admin 自动欢迎、申请说明与日志；新增 `onebot_group_event` 真实 WebSocket 测试，mock 协议端发 lifecycle + `notice.group_increase`，断言宿主用 `send_group_msg` 发回纯文本 `welcome 20009`、不带 `reply` 段。
- **未做（17.38 时点）**：自动批准/拒绝入群申请（`set_group_add_request`）、按关键词自动撤回、QQ 官方群事件、微信/抖音 native adapter、飞书/Telegram/Discord 的群事件。`admin` 当时只在 OneBot 上有真实事件来源，其它平台即使写了群事件代码也不会被推到。
- **边界**：群事件只进 admin 的会话 KV 管理日志，不写入 P31 的平台正式会话；`PlatformSessionJournal::record_inbound` 目前只收非空 `text`，群事件的欢迎出站可能单独形成 assistant 轮。要合并这两条账本，需要先决定“事件轮”在正式会话里的展示角色。
- **闸门**：`cargo test --workspace --tests` 跑完 131 个 target，2,616 passed / 0 failed / 31 ignored；补上戳一戳日志断言后，`community_template_flow` 14 passed 单独复跑。`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo run -p xtask -- gen --check`、`cargo run -p xtask -- deps` 均通过。Web `pnpm check` 107 files / 1,137 passed，首屏 JS `394,806 / 400,000 B`、gzip `125,407 / 130,000 B`、CSS `89,966 / 94,000 B`。

### 17.39 群事件扩到 Telegram / 飞书 / Webhook（2026-12-04）

17.38 的群事件只有 OneBot 一个来源，用户指出“不能只有 QQ”。这一节沿同一份 `NormalizedInbound` 契约扩平台，不新增运行时分支。

- **Telegram**：`getUpdates` 的 `allowed_updates` 从 `["message"]` 扩到 `["message","chat_join_request"]`；`new_chat_members` / `left_chat_member` 是 `message` 服务消息，`chat_join_request` 是顶层 update。`normalize_updates` 一条 update 可产出 0..n 条事件，入群/退群的 `senderId` 是当事人、`operatorId` 是邀请/移除者、`targetId` 是当事人；事件 `replyTo` 为 `None`，因为 Telegram 可以直接 `sendMessage(chat_id)` 主动发。
- **飞书**：事件类型改从 `header.event_type` 读取（兼容旧夹具的 `event.type`）；`im.chat.member.user.added_v1` / `deleted_v1` 的 `users[]` 按人拆成多条，`operator_id` 进 `operatorId`；`im.message.recalled_v1` 把 `message_id` 进 `targetId`、`recall_time` 当 `receivedAt`。一条回调带多个用户时，`handle_request` 逐条投递，不再只取第一个。机器人没订阅或不处理的事件（如 `im.chat.member.bot.added_v1`）返回 200 + `ignored`，避免飞书按失败重投。
- **Webhook**：群事件可以只带 `eventType`（`text` 可为空），并可选 `targetId` / `operatorId`；这是给企业微信、钉钉或自建桥接的统一入口，不代表这些平台原生支持成员事件。
- **测试**：`hbot-adapters` 新增 Telegram 入群/退群/入群申请单测、`allowed_updates` 订阅断言、飞书真实 HTTP 回调签名 + 两人入群拆条 E2E、飞书 v2 `header.event_type` 单测、Webhook 无文本事件单测。`platforms_http` 的飞书测试用真实 TCP 监听、真实签名，不是纯函数。
- **仍未做（17.39 时点）**：QQ 官方群成员事件、Discord 成员事件、企业微信/钉钉原生成员事件、微信/抖音 native adapter。QQ 官方与 Discord 已由 §17.40 补齐；企业微信/钉钉仍只能经 Webhook 桥接。
- **边界**：平台主动发送能力决定欢迎语是否可用；Telegram/飞书可用，QQ 官方在 17.39 时点不可用，§17.40 已补主动消息。群事件仍只进 admin 的会话 KV 管理日志，不写 P31 平台正式会话。
- **闸门**：`cargo test --workspace --tests` 131 个 target，2,624 passed / 0 failed / 31 ignored；`cargo test -p hbot-adapters` 的 136 个单测与 20 个 `platforms_http` 全过。`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo run -p xtask -- gen --check`（162 个文件 + 3 个 `hbot.d.ts`）、`cargo run -p xtask -- deps`（19 crate / 60 边，0 violation）均通过。Web `pnpm check` 107 files / 1,137 passed，首屏 JS `394,806 / 400,000 B`、gzip `125,407 / 130,000 B`、CSS `89,966 / 94,000 B`。
- **未验证**：真实 Telegram / 飞书账号的“平台事件 → runtime → admin 欢迎”端到端没有跑；当前是适配器单测、飞书真实 HTTP 回调 loopback E2E、P33 的 fake adapter 运行时测试三段证据。

### 17.40 群事件补齐 QQ 官方与 Discord（2026-12-04）

17.39 剩下的两个硬边界是 QQ 官方成员事件没有 `msg_id`、Discord 成员事件没有 `channel_id` 且要特权 intent。这一节沿用同一份事件契约，补两个适配器的入站归一化，并把运行时出站从“只允许被动回复”放开到主动消息。

- **QQ 官方入站**：`normalize_events` 识别 `GROUP_MEMBER_ADD` / `GROUP_MEMBER_REMOVE` / `GROUP_JOIN_REQUEST`，分别映射 `member_joined` / `member_left` / `join_request`；`targetId` 是 `member_openid`，入群申请的 `operatorId` 取 `invited_by`，`text` 取 `verify_info.verify_message`（缺省用昵称）。成员事件没有 `d.id`，幂等键优先顶层事件 `id`、其次 `s` 序号；`reply_to = None`。时间取秒级 `d.timestamp`，入群申请兜底 `apply_at`。机器人账号的入群申请直接跳过（`bot: true`）。
- **QQ 官方出站**：`QqSender::send_group_active` / `send_c2c_active` 从“恒 Unsupported”改为真实 `POST /v2/{groups|users}/{openid}/messages`，请求体 `{content,msg_type:0}`，不带 `msg_id` / `msg_seq`；带内联键盘时改发 `markdown + msg_type:2 + keyboard`，仍不带消息 ID。平台没有主动推送权限时错误码（如 `40034105`）原样返回，不伪造成功。`SendReceipt` 的 `msg_seq` / `reply_to` 改为 `Option`，主动消息为 `None`。
- **运行时出站**：`dispatch_outbound` 按 `reply_to` 分流——`Some(id)` 走被动回复，`None` 走主动消息（群事件欢迎、定时任务、`ctx.notify`），`Some("")` 明确报 -32005 而不是悄悄降级成主动推送；`PassiveReply` 端口新增 `send_group_active` / `send_c2c_active`（默认拒绝，`QqSender` 覆盖），这样群事件没有 `d.id` 时也不会在运行时层被旧“只允许被动回复”逻辑挡住。
- **QQ intent**：`QqConfig::with_group_member_events(bool)` 控制 `GROUP_MEMBER_EVENT (1<<24)`；`QqConfig::new` 仍保守只开 `1<<25`，运行时默认打开，`HBOT_QQ_GROUP_EVENTS=0` 可关闭，避免未授权机器人被网关断连。
- **Discord 入站**：`INTENTS` 增加 `GUILD_MEMBERS (2)`；`normalize_events` 识别 `GUILD_MEMBER_ADD` / `GUILD_MEMBER_REMOVE` / `MESSAGE_DELETE` / `MESSAGE_DELETE_BULK`，成员事件映射 `member_joined` / `member_left`，删除事件映射 `message_recalled`（`targetId` 是被删消息 ID），`reply_to = None`，`user.bot=true` 的成员事件跳过。`GUILD_CREATE` 时缓存 `guild_id -> system_channel_id`（没有系统频道取第一个非 NSFW 文本频道），成员事件用该频道作为会话；缓存缺失时用 `guild:<guild_id>` 合成会话。
- **Discord 出站**：`send_message` / `send_attachment` 遇到 `guild:<id>` 先 `GET /guilds/{id}` 取系统频道，再 `GET /guilds/{id}/channels` 兜底找文本频道；群管的 `guild_id_for_channel` 也接受合成会话，成员事件上可以直接 `kick` / `mute`。
- **测试**：`hbot-adapters` 新增 QQ 三类成员事件单测、缺字段跳过与机器人申请跳过、QQ 网关成员事件端到端（断言 intents 与 `reply_to=None`）、QQ 主动消息请求体与主动键盘测试、`QqConfig` intent 位测试；Discord 成员事件单测、`MESSAGE_DELETE` / `MESSAGE_DELETE_BULK` 撤回事件单测、`GUILD_CREATE` 缓存频道端到端、`guild:` 合成会话发送测试、机器人成员跳过；`hbot-rpc` 的 `qq_runtime` 新增“无 `reply_to` 走主动端点、带键盘、空 `reply_to` 不降级”的集成测试；`platforms_http` 的 Discord Identify intent 断言改为含 `2`。
- **仍未做**：QQ 入群申请的自动批准/拒绝已由 §17.41 补上（`approve_join` / `reject_join`），但真实申请 E2E 仍未做；Discord 入群申请（平台无对应事件）、企业微信/钉钉原生成员事件、微信/抖音 native adapter 仍未接。
- **未验证**：QQ 官方与 Discord 都没有真实账号的“平台事件 → runtime → admin 欢迎”端到端；当前证据是真实网关/HTTP loopback、适配器单测与 runtime 出站集成测试。QQ 的 `GROUP_MEMBER_EVENT` 权限、Discord 的 `GUILD_MEMBERS` 后台开关必须由部署方开通；QQ 主动消息还需要平台授予主动推送权限。
- **闸门**：`cargo test --workspace --tests` 跑完 131 个 target，2,639 passed / 0 failed / 31 ignored；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo run -p xtask -- gen --check`（162 个文件 + 3 个 `hbot.d.ts`）、`cargo run -p xtask -- deps`（19 crate / 60 边，0 violation）均通过。本轮没有改前端，Web 闸门沿用 §17.39 的结果。

### 17.41 QQ 频道、富媒体、入站附件与入群审批（2026-12-04）

17.40 之后 QQ 官方还剩四块适配器边界：频道消息、群/单聊富媒体、入站附件、入群审批。这一轮把它们补成可编译、可测试的实现；真实账号 E2E 仍只在 token 层验证过。

- **频道出站**：`QqSender` 新增 `send_channel_passive` / `send_channel_active`（`POST /channels/{channel_id}/messages`）；频道接口没有 `msg_seq`，被动只带 `msg_id`。频道图片走 multipart `file_image`，音频/普通文件在本地明确拒绝（平台没有对应字段）。
- **群/单聊富媒体**：`send_group_attachment` / `send_c2c_attachment` 先上传 `/v2/groups|users/{openid}/files`（`file_type` 1/3/4，base64 `file_data`，`srv_send_msg=false`），再用 `msg_type=7` + `media.file_info` 发送；被动带 `msg_id`/自增 `msg_seq`，主动不带。
- **入站附件**：`qq/normalize.rs` 把 `d.attachments` 映射成共用 `InboundAttachment`：`image/*` → image，`voice`/`audio/*` → audio（优先 `voice_wav_url`），其余 → file；保留文件名、大小、宽高，不代下载。
- **入群审批**：契约新增 `GroupActionKind::ApproveJoin` / `RejectJoin`（序列化 `approve_join` / `reject_join`）。`QqSender` 调 `POST /v2/groups/{group_openid}/approval_join_request/{member_openid}`，`op=approve|decline`；`reject_join` 的 `text` 作为可选 `reject_reason`（≤128 字节），空串不发。`GroupAdmin` 端口、`QqAdapter::group_action`、`platform_catalog`（QQ 6 个群管标签）和 `hbot.d.ts` 的 action 联合类型同步。
- **边界**：`add_to_member_blacklist` 当时没有进共用契约，保持平台默认 `false`（17.46 已补）；入群申请列表、自动审批策略、群黑名单、频道管理在本轮仍未接，后续 17.47–17.50 已补上群黑名单、申请列表与自动审批策略，频道管理仍未接。QQ 频道图片/富媒体/入站附件/入群审批都只在进程内假平台或夹具上验证过请求形状，真实频道和真实入群申请 E2E 未做；真实 token 探针只覆盖 `getAppAccessToken`。
- **闸门**：`cargo test --workspace --tests` 131 个 target，2,648 passed / 0 failed / 31 ignored；全量 clippy、fmt check、`gen --check`（162 + 3 个文件）、`deps`（19 crate / 60 边，0 violation）通过。Web `tsc --noEmit` 通过；ESLint 0 error、6 个既有 hook warning。

### 17.42 Telegram 入群审批（2026-12-04）

17.41 只接了 QQ 官方的入群审批；Telegram 侧此前只归一化 `chat_join_request`，能力目录也登记为“未接”。这一轮把同一组契约动作接到 Telegram Bot API。

- **客户端**：`TelegramClient` 新增 `approve_chat_join_request` / `decline_chat_join_request`，分别调用 `approveChatJoinRequest` / `declineChatJoinRequest`，body 只有 `chat_id` + `user_id`。
- **运行时**：`TelegramAdapter::group_action` 的 `ApproveJoin` / `RejectJoin` 从 `Unsupported` 改为真实调用；`user` 必须是 Telegram 数字用户 ID。`reject_join` 带非空 `text` 时明确 `Invalid`，因为平台没有拒绝理由字段，不静默丢弃。
- **能力目录**：Telegram 群管标签从 6 个扩到 8 个，补 `group:approve_join` / `group:reject_join`；Web mock state 同步。
- **测试**：`platforms_http::telegram_group_actions_post_documented_bodies` 扩到 9 个请求，新增通过/拒绝两个 body 断言。
- **文档**：`docs/07` 平台矩阵、`docs/28` 群管统计、`docs/bot-platform-docs/platforms/telegram.md`、`crates/hbot-adapters/README.md` 同步。
- **边界**：真实 Telegram 群入群申请 E2E 未做；需要群开启“加入请求”且机器人是管理员。`reject_join` 的拒绝理由平台不支持。

### 17.43 Discord 改昵称（2026-12-04）

Discord 的 `set_card` 此前在适配器里明确 `Unsupported`，但平台有现成的 `PATCH /guilds/{guild}/members/{user}` `nick` 字段。这一轮把它接上。

- **客户端**：`DiscordClient::modify_member_nick` 先按频道反查 `guild_id`，再 `PATCH` 成员 `nick`；空串表示清除昵称；Discord 上限 32 字符，适配器在本地先拒。
- **运行时**：`DiscordAdapter::group_action` 的 `SetCard` 从 `Unsupported` 改为真实调用；`set_admin` / `set_whole_ban` / `set_title` 仍明确不支持。
- **能力目录**：Discord 群管标签从 4 个扩到 5 个，补 `group:set_card`；Web mock state 同步。
- **测试**：`platforms_http::discord_group_actions_lookup_guild_then_timeout_kick_and_delete` 新增 `nick` body 断言和 33 字符本地拒绝；全量测试仍是 131 target、2,648 passed / 0 failed / 31 ignored。
- **文档**：`docs/07` 矩阵、`docs/28` 群管统计、`docs/bot-platform-docs/platforms/discord.md`、`crates/hbot-adapters/README.md` 同步；Discord intents 文档从 37377 修正为 37379（含 `GUILD_MEMBERS`）。
- **边界**：真实 Discord 改昵称 E2E 未做；需要 `MANAGE_NICKNAMES` 权限，且不能改服务器所有者。

### 17.44 企业微信应用群踢人（2026-12-04）

17.43 之后，企业微信仍是“群管 0 个动作”。平台确实没有成员级禁言/撤回/改名片接口，但 `appchat/update` 提供了 `del_user_list`，可以踢出**本应用创建**的群聊成员。

- **客户端**：`WecomClient::remove_chat_member` 调 `POST /cgi-bin/appchat/update`，body `{"chatid": "...", "del_user_list": ["userid"]}`；不顺手带 `add_user_list` / `name` / `owner`，避免一次踢人顺带改群。`chatid` 或 `userid` 为空时本地 `Invalid`，平台 `errcode != 0` 原样映射失败。
- **运行时**：`WecomAdapter::group_action` 只映射 `Kick`；`mute` / `unmute` / `recall` / `set_card` / `set_admin` / `set_whole_ban` / `set_title` / 入群审批仍明确 `Unsupported`，不静默成功。
- **能力目录**：企业微信群管标签从 0 个改为 1 个（`group:kick`）；Web mock state 同步。
- **测试**：`platforms_http::wecom_removes_a_chat_member_via_appchat_update` 用假企业微信 API 断言 `gettoken` 后只发一次 `appchat/update`，body 只含 `chatid` 与 `del_user_list`；`hbot-rpc` 的能力目录测试从“企微 0 个”改为 1 个。
- **边界**：企业微信只允许应用操作**自己创建**的群聊，且应用可见范围必须是根部门；普通成员群、客户群不能由应用直接踢人。真实企业微信应用群 E2E 未做，当前证据是 loopback HTTP 请求形状。
- **闸门**：`cargo test --workspace --tests` 131 个 target，2,649 passed / 0 failed / 31 ignored；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo run -p xtask -- gen --check`（162 + 3 个文件）、`cargo run -p xtask -- deps`（19 crate / 60 边，0 violation）通过；Web `tsc --noEmit` 通过，ESLint 0 error / 6 个既有 hook warning。

### 17.45 OneBot 入群审批（2026-12-04）

17.41/17.42 补了 QQ 官方与 Telegram 的入群审批，OneBot 仍是矩阵里唯一“能收到申请、不能批”的入口。根因不是 `set_group_add_request` 不存在，而是入站事件没有把申请句柄带到功能包，群管契约也没有字段传回去。

- **事件字段**：`NormalizedInbound` 增加 `request_id` / `request_sub_type`（OneBot `request.group` 的 `flag` / `sub_type`），`payload_json` 输出 `requestId` / `requestSubType`，`event_json` 把两者摊到 `ctx` 上；没有申请的普通消息和群事件是 `null`。
- **群管契约**：`GroupActionRequest` 增加 `request_id` / `request_sub_type`，`GroupActionOptions` 增加 `requestId` / `requestSubType`；全局校验非空、长度上限 128 / 16 字节。除 `approve_join` / `reject_join` 外的动作带这两个字段会 `HBOT_GROUP_INVALID`，避免调用方混用。
- **OneBot 客户端**：`set_group_add_request(flag, sub_type, approve, reason)` 发 `set_group_add_request`，参数只含 `flag` / `sub_type` / `approve`，拒绝理由非空时才加 `reason`；不伪造 `group_id`。
- **运行时**：`OneBotAdapter::group_action` 把 `ApproveJoin` / `RejectJoin` 从 `Unsupported` 改为真实调用；缺 `requestId` / `requestSubType` 或 `sub_type` 不是 `add` / `invite` 时本地 `Invalid`，平台错误走 `Failed`。
- **能力目录**：OneBot 群管标签从 8 个扩到 10 个，补 `group:approve_join` / `group:reject_join`；Web mock state 与 `hbot.d.ts` 同步。
- **测试**：`onebot_client::group_actions_use_documented_onebot_wire_shapes` 从 8 个请求扩到 10 个，断言批准不带 `reason`、拒绝带 `reason`；`onebot_normalize::group_request_keeps_comment_and_is_stable_across_redelivery` 断言 `requestId` / `requestSubType` 进入 payload；`hbot-core` 的入群审批测试补“带申请句柄可过、把句柄给 kick 被拒、空白句柄被拒”。
- **边界**：OneBot 的 `flag` 只在申请事件里有，功能包必须把 `ctx.requestId` / `ctx.requestSubType` 原样回传，不能拿申请人 QQ 号代替；OneBot 没有申请列表与自动审批策略接口（QQ 官方已在 17.48 / 17.50 接上）；OneBot 的 `set_group_add_request` 没有拉黑参数，传 `addToMemberBlacklist: true` 会明确 `Invalid`。真实 OneBot 账号的“申请事件 → 批准/拒绝”E2E 未做。
- **闸门**：`cargo test --workspace --tests` 131 个 target，2,649 passed / 0 failed / 31 ignored；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo run -p xtask -- gen --check`（162 + 3 个文件）、`cargo run -p xtask -- deps`（19 crate / 60 边，0 violation）通过；Web `tsc --noEmit` 通过，ESLint 0 error / 6 个既有 hook warning。

### 17.46 QQ 拒绝入群时拉黑（2026-12-04）

17.41 接 QQ 入群审批时只发了 `op=approve|decline` 和可选的 `reject_reason`；平台请求体还有 `add_to_member_blacklist`，契约里没有对应字段，所以“拒绝并拉黑”只能先拒绝、再调 `POST /v2/groups/{group_openid}/member_blacklist`，两步不是原子操作，中途失败会留下“已拒绝但没拉黑”的状态。

- **契约**：`GroupActionRequest` 增加 `add_to_member_blacklist: Option<bool>`，`GroupActionOptions` 增加 `addToMemberBlacklist?: boolean`；只有 `reject_join` 接受该字段，`approve_join` / `kick` 等带它会 `HBOT_GROUP_INVALID`。`false` 表示保持平台默认，不发字段。
- **QQ 客户端**：`QqSender::reject_join_request(..., block)` 在 `block=true` 时给请求体加 `"add_to_member_blacklist": true`；`false` 时不加，避免把“拒绝”升级成“拉黑”。
- **运行时**：`QqAdapter::group_action` 把契约字段传给 `GroupAdmin` 端口；OneBot 与 Telegram 的 `reject_join` 收到 `true` 会本地 `Invalid`，不静默忽略，因为两者的拒绝接口没有黑名单参数。飞书 / Discord / 企业微信仍是明确的 `Unsupported`。
- **测试**：`hbot-core` 的入群审批测试补“reject 可带拉黑、approve 带拉黑被拒、kick 带拉黑被拒”；`qq_send` 断言拒绝并拉黑的 body 同时含 `reject_reason` 与 `add_to_member_blacklist`；`qq_runtime` 的假群管端口记录 `block` 并断言映射。
- **边界**：真实 QQ 群“拒绝并拉黑”E2E 未做；平台要求机器人是群管理员，且拉黑是群级黑名单，不会同步到其它群。独立的群黑名单操作在 17.47 接入；本字段只覆盖审批请求体里的原子拉黑。`join_request_id` 已在 17.48 通过入群申请列表接上，事件本身仍不带该字段。
- **闸门**：`cargo test --workspace --tests` 131 个 target，2,649 passed / 0 failed / 31 ignored；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo run -p xtask -- gen --check`（162 + 3 个文件）、`cargo run -p xtask -- deps`（19 crate / 60 边，0 violation）通过；Web `tsc --noEmit` 通过，ESLint 0 error / 6 个既有 hook warning。

### 17.47 QQ 独立群黑名单动作（2026-12-04）

17.46 只覆盖了“拒绝入群时顺带拉黑”的原子字段；已经进群的人要拉黑/解除，得走平台独立的群黑名单接口。本次把它接进 C7。

- **契约**：`GroupActionKind` 增加 `AddBlacklist` / `RemoveBlacklist`，稳定名 `add_blacklist` / `remove_blacklist`；两者都要求 `user`，拒绝 `message_id` / `request_id` / `text` / `duration_seconds` / `enabled`；`add_to_member_blacklist` 对这两个动作也本地 `Invalid`，避免和审批语义混用。
- **QQ 客户端**：`QqSender::add_group_blacklist` / `remove_group_blacklist` 共用 `change_group_blacklist(group, member, op)`，`POST /v2/groups/{group_openid}/member_blacklist`，body 只带 `{"op":"add"|"del","member_openids":[member]}`；响应里的 `fail_openids` 非空时返回 `AdapterError::protocol`，不把部分失败当成功。
- **运行时**：`GroupAdmin` 端口与 `QqAdapter::group_action` 映射两个新动作；OneBot / Telegram / Discord / 飞书显式 `Unsupported`，不用禁言或封禁冒充群黑名单。
- **目录与类型**：`platform_catalog` 的 QQ 标签从 6 个扩到 8 个；`hbot-code` 的未知动作提示与 `hbot.d.ts` 的 action 联合类型同步；Web mock 的 QQ 能力标签同步。
- **测试**：`qq_send` 的群管用例扩到 9 条请求，断言 `member_blacklist` 的 add/del body；新增 `fail_openids` 非空必须报错的用例；`qq_runtime` 的假群管端口记录两个新动作并断言映射。
- **边界**：群黑名单是平台内邀能力，未获白名单会返回 `11253`；目标在群中时平台不允许加入黑名单，runtime 目前不做“是否在群”的本地预检，由平台报错。真实白名单账号 E2E 未做。
- **闸门**：`cargo test --workspace --tests` 131 个 target，2,650 passed / 0 failed / 31 ignored；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo run -p xtask -- gen --check`（162 + 3 个文件）、`cargo run -p xtask -- deps`（19 crate / 60 边，0 violation）通过；Web `tsc --noEmit` 通过，ESLint 0 error / 6 个既有 hook warning。

### 17.48 QQ 入群申请列表与精确审批（2026-12-04）

17.41 接审批时只能拿 `GROUP_JOIN_REQUEST` 事件里的 `member_openid` 去审；平台请求体其实支持 `join_request_id`，而列表接口能给出每条申请的 ID。没有列表时，同一成员多次申请只能“按人审”，无法确定审的是哪一条。本次补上列表查询与精确审批。

- **契约**：`hbot-core` 新增 `GroupJoinRequest` / `GroupJoinRequestPage` / `GroupJoinReviewQa` / `GroupQueryError` / `GroupJoinRequestSink`，以及 `validate_join_request_query`（默认 20、1..=50、游标非空且 ≤256 字节）。`GroupActionRequest` 的 `request_id` 在 QQ 侧明确映射为 `join_request_id`，OneBot 仍是 `flag`。
- **宿主闸门**：`GroupSlot` 增加独立的查询端口与 `list_join_requests`：没声明 `capabilities.group` 报 `NotDeclared`；没声明 `approve_join` / `reject_join` 报 `Denied`；参数非法报 `Invalid`；没装查询端口报 `Unavailable`。查询和动作分开端口，避免“能审批”被误当成“能执行任意群管”。
- **QQ 客户端**：`QqSender::list_join_requests` 调 `GET /v2/groups/{group_openid}/join_request_list?limit=...&cursor=...`；解析 `list` / `next_cursor`，缺 `join_request_id` 或 `member_openid` 直接报协议错误；`verify_info` 的 `method` / `verify_message` / `review_qa_list` 归一化。`approve_join_request` / `reject_join_request` 增加可选 `join_request_id`，空值不发。
- **接线**：`BotAdapter` 默认 `Unsupported`；`Supervisor` 只在 `Running` / `Degraded` 放行；`LateGroupSink` 同时实现动作与查询端口；`SandboxCapabilities` / `SandboxHandler` / `compile` / `start` 把同一个晚绑定端口同时装进两条路径；`QqAdapter::list_join_requests` 经 `GroupAdmin` 端口映射，错误统一 `query_failed`。
- **JS / 类型**：`ctx.group.listJoinRequests({ conversationId, cursor?, limit? })` 返回 `{ requests, nextCursor }`；未知字段、缺 `conversationId`、类型错误都在桥层拒绝。`hbot.d.ts` 新增 `GroupJoinRequest` / `GroupJoinRequestPage` / `GroupJoinRequestQuery` 与 `GroupApi.listJoinRequests`。
- **跨平台边界**：Telegram 的审批只认 chat + user，收到 `requestId` 会本地 `Invalid`，不静默忽略；OneBot 没有列表接口，仍是 `Unsupported`；Discord / 飞书 / 企业微信同样是明确的 `Unsupported`。
- **测试**：`hbot-core` 加入群查询默认值与边界；`hbot-code` 加 `GroupSlot` 的声明 / 白名单 / 参数闸与 JS 参数解析（未知字段、缺字段、类型错误）；`qq_send` 新增列表分页与 `verify_info` 映射、断言 `join_request_id` 进入审批请求体；`qq_runtime` 的假群管端口实现列表查询并断言 `requestId` 透传；`hbot-rpc` 单测覆盖 Telegram 拒绝 `requestId`。
- **边界**：真实 QQ 群入群申请列表与精确审批 E2E 未做；平台要求机器人为群管理员，30 QPM 的列表配额也不在适配器内做自动翻页/退避。自动审批策略已在 17.50 接上；群黑名单查询已在 17.49 接上。
- **闸门**：`cargo test --workspace --tests` 131 个 target，2,658 passed / 0 failed / 31 ignored；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo run -p xtask -- gen --check`（162 + 3 个文件）、`cargo run -p xtask -- deps`（19 crate / 60 边，0 violation）通过；Web `tsc --noEmit` 通过，ESLint 0 error / 6 个既有 hook warning。

### 17.49 QQ 群黑名单查询与统一查询端口（2026-12-04）

17.47 只接入了黑名单增删；项目想知道“现在名单里到底有谁”只能靠平台后台。QQ 官方有 `GET /v2/groups/{group_openid}/member_blacklist`，本次补上分页查询。为避免每加一个只读列表就再布一套端口，把原来的 `GroupJoinRequestSink` 提升为通用的 `GroupQuerySink`，同时提供入群申请与黑名单两个方法。

- **契约**：`hbot-core` 新增 `GroupBlacklistUser` / `GroupBlacklistPage` / `GroupBlacklistFuture` 与 `validate_group_blacklist_query`（默认 20、1..=100、游标 ≤256 字节；上限与入群申请的 50 不同）。`GroupJoinRequestSink` 重命名为 `GroupQuerySink`，新增 `list_blacklist`；错误仍复用 `GroupQueryError` / `HBOT_GROUP_*`。
- **宿主闸门**：`GroupSlot::list_blacklist` 要求项目声明 `add_blacklist` 或 `remove_blacklist`：空声明 `NotDeclared`；两个动作都没声明 `Denied`；参数非法 `Invalid`；没装查询端口 `Unavailable`。能查黑名单不等于能踢人/禁言，仍按动作白名单分开判。
- **QQ 客户端**：`QqSender::list_group_blacklist` 调 `GET /v2/groups/{group_openid}/member_blacklist?limit=...&cursor=...`；解析 `users[]` 的 `member_openid` / `username` / `union_openid` / `banned_at` / `bot` 与 `next_cursor`，缺 `users` 或缺 `member_openid` 直接报协议错误。`limit` 在本地先限制 1..=100。
- **接线**：`BotAdapter` 默认 `Unsupported`；`Supervisor` 只在 `Running` / `Degraded` 放行；`BotHandle` 透传；`LateGroupSink` 改实现 `GroupQuerySink` 并同时实现两个列表方法；`SandboxCapabilities` / `SandboxHandler` / `compile` / `start` 的类型同步改名；`QqAdapter::list_blacklist` 经 `GroupAdmin::list_group_blacklist` 映射，错误统一 `query_failed`。
- **JS / 类型**：`ctx.group.listBlacklist({ conversationId, cursor?, limit? })` 返回 `{ users, nextCursor }`，成员字段是 `user` / `username` / `unionId?` / `bannedAt` / `bot`；未知字段、缺 `conversationId`、类型错误在桥层拒绝。`hbot.d.ts` 新增 `GroupBlacklistUser` / `GroupBlacklistPage` / `GroupBlacklistQuery` 与 `GroupApi.listBlacklist`。
- **测试**：`hbot-core` 加黑名单查询默认值与边界；`hbot-code` 加 `GroupSlot` 的声明 / 白名单 / 参数闸（`limit=101` 必须本地拒绝）与查询端口记录；`qq_send` 新增两页 `GET member_blacklist` 断言路径、`limit` / `cursor` 与用户字段映射；`qq_runtime` 的假群管端口实现黑名单查询并断言 `list_blacklist` 透传；`hbot-rpc` 晚绑定端口在未绑定时对两个列表都报 `Unavailable`。
- **边界**：真实 QQ 群黑名单查询 E2E 未做；该接口目前是平台内邀能力，未获白名单会返回 `11253`，适配器原样转成 `HBOT_GROUP_FAILED`。只做单页查询，不自动翻页、不落库；自动审批策略已在 17.50 接上。
- **闸门**：`cargo test --workspace --tests` 131 个 target，2,664 passed / 0 failed / 31 ignored；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo run -p xtask -- gen --check`（162 + 3 个文件）、`cargo run -p xtask -- deps`（19 crate / 60 边，0 violation）通过；Web `tsc --noEmit` 通过，ESLint 0 error / 6 个既有 hook warning。

### 17.50 QQ 入群自动审批策略（2026-12-04）

17.41–17.49 只能“来一条申请、批一条”：机器人必须在收到 `GROUP_JOIN_REQUEST` 后自己决定，无法把“这些群按白名单自动通过”提前存到平台。QQ 官方有机器人级的 `join_approval_strategy`，一个策略可关联最多 100 个群，并支持白名单与定时全量扫描；本次把它接进 C7。

- **契约**：`hbot-core` 新增 `JoinApprovalStrategy` / `JoinApprovalStrategyPage` / `CreateJoinApprovalStrategy` / `JoinApprovalStrategyCreated` / `JoinApprovalGroupOp` / `JoinApprovalGroupAction` / `UpdateJoinApprovalStrategy` / `JoinApprovalStrategyUpdated` / `UpdateJoinApprovalWhitelist` / `JoinApprovalWhitelistResult` / `JoinApprovalStrategyCommand` / `JoinApprovalStrategyOutcome` / `JoinApprovalStrategyFuture` / `GroupApprovalStrategySink`。校验覆盖：创建必须 `groupOpenids` 与 `groupIds` 二选一且非空、最多 100 群、`groupIds` 必须是十进制 `u64`；修改至少给一个字段，`groupAction` 必须有 `op`；白名单单次 1..=10000 个、号码必须是十进制；备注按字符数限制 255；列表默认 20、最大 50、游标 ≤256 字节。
- **为什么不复用 `GroupQuerySink`**：自动审批策略是机器人级写配置，不是“查某个群”；塞进通用查询端口会让“能查群列表”被误当成“能改机器人审批策略”。因此新增独立端口，授权只认 `approve_join`：空声明 `NotDeclared`；声明了别的动作但没有 `approve_join` 是 `Denied`；宿主没装端口 `Unavailable`；端口返回错误结果 `Failed`。
- **QQ 客户端**：`QqSender::join_approval_strategy` 按命令分六路，端点分别是 `GET/POST /v2/groups/join_approval_strategy`、`PATCH/DELETE /v2/groups/join_approval_strategy/{strategy_id}`、`POST .../{strategy_id}/execute`（无请求体）、`POST .../{strategy_id}/whitelist_users`。创建/修改的 `is_enable` 线值转成 `on` / `off`；`group_ids` 转成 JSON 数字；列表解析 `strategies[]` 的 `strategy_id` / `group_openids` / `group_ids` / `whitelist_user_count` / `is_enable` / `expire_at` / `created_at` / `updated_at` / `remark` 与 `next_cursor`；响应缺关键字段、`is_enable` 不是 `on/off` 都报协议错误。
- **接线**：`GroupAdmin` 增加 `join_approval_strategy`；`QqAdapter` 经端口映射，错误统一 `query_failed`；`BotAdapter` 默认 `Unsupported`；`Supervisor` 只在 `Running` / `Degraded` 放行；`LateGroupSink` 同时实现 `GroupApprovalStrategySink`；`SandboxCapabilities` / `SandboxHandler` / `compile` / `start` 增加 `group_approval` 装配。
- **JS / 类型**：`ctx.group.listJoinApprovalStrategies({ cursor?, limit? })`、`createJoinApprovalStrategy(...)`、`updateJoinApprovalStrategy(...)`、`deleteJoinApprovalStrategy(...)`、`executeJoinApprovalStrategy(...)`、`updateJoinApprovalWhitelist(...)`。列表返回 `{ strategies, nextCursor }`；策略字段是 `strategyId` / `groupOpenids` / `groupIds`（字符串数组）/ `whitelistUserCount` / `isEnable` / `expireAt` / `createdAt` / `updatedAt` / `remark`；创建返回 `{ strategyId, isEnable, expireAt }`；修改返回 `{ isEnable, expireAt }`；白名单返回 `{ strategyId, whitelistUserCount, updatedAt }`。`groupIds` 接受字符串或安全整数，超出 `Number.MAX_SAFE_INTEGER` 在桥层拒绝，避免群号被静默改值。`hbot.d.ts` 同步新增 12 个类型与 6 个 `GroupApi` 方法。
- **测试**：`hbot-core` 加策略查询 / 创建 / 修改 / 白名单的默认值与边界、备注按字符计数；`hbot-code` 加 `GroupSlot` 的授权顺序（空声明 / 缺 `approve_join` / 未装端口）、参数先于端口、六条命令透传、错误 outcome 映射，以及 JS 参数解析（可选列表参数、群号字符串/安全整数、未知字段、`groupAction.op`、白名单数组）；`qq_send` 新增 3 条用例，断言六个端点的路径 / 方法 / 请求体（含 `on` / `off`、`group_ids` 数字、`group_action`、execute 无 body、`fail` 前不发网络请求）；`qq_runtime` 的假群管端口实现策略命令并断言透传。
- **边界**：真实 QQ 自动审批策略 E2E 未做；创建策略要求机器人是群管理员，策略执行是平台异步全量扫描（约 10 分钟），适配器只提交受理结果，不轮询任务状态；平台最多 20 条策略、单策略最多 100 群、白名单总量约 10 万，当前都不在本地做跨请求累计校验，只校验单次请求边界。
- **闸门**：`cargo test --workspace --tests` 131 个 target，2,683 passed / 0 failed / 31 ignored；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo run -p xtask -- gen --check`（162 + 3 个文件）、`cargo run -p xtask -- deps`（19 crate / 60 边，0 violation）通过；Web `tsc --noEmit` 通过，ESLint 0 error / 6 个既有 hook warning。

### 17.51 统一群成员列表（2026-12-04）

17.42–17.50 已经把群管动作、入群申请、黑名单和自动审批策略补齐，但“踢人前先选目标”仍然做不到：JS 只能拿到单个 `ctx.userId`，没法枚举群成员。本次给 C7 加一条只读的 `ctx.group.listMembers`，覆盖已有 `kick` 能力的五个平台。

- **契约**：`hbot-core` 新增 `group_member.rs`：`GroupMemberRole`（`owner/admin/member/unknown`）、`GroupMember`（`user` / `username` / `role` / `bot?` / `unionId?` / `title?`）、`GroupMemberPage`（`members` / `nextCursor`）、`GroupMemberFuture`、`validate_group_member_query`；默认 20、上限 30（对齐 QQ 官方单次 30 条），游标 ≤256 字节。未知平台角色一律 `unknown`，不猜成 `member`。
- **端口与授权**：不新开端口，只给 `GroupQuerySink` 加默认 `list_members`（默认 `Unsupported`），已有实现不需要改签名。授权只认 `kick`：空 `capabilities.group` → `NotDeclared`；没有 `kick` → `Denied`（查询成员是踢人的前置动作）；宿主没装查询端口 → `Unavailable`；平台没有接口 → `Unsupported`。只声明撤回/禁言的项目不能顺手枚举全群。
- **平台接线**：QQ 官方 `GET /v2/groups/{group_openid}/members`（平台只有 `cursor`、没有 `limit`，适配器用 `m:{offset}:{platformCursor}` 本地游标按 `limit` 切片，页内还有剩余时重取同一平台页）；飞书 `GET /open-apis/im/v1/chats/{chat_id}/members`（`page_token` + `has_more`，没有角色字段，统一 `unknown`）；Discord 先 `GET /channels/{channel}` 反查 guild，再 `GET /guilds/{guild_id}/members`（`after` 雪花 ID，满页才续页，需要 `GUILD_MEMBERS`）；OneBot `get_group_member_list`（`card` 优先、`nickname` 回退，十进制 offset 本地切片）；企业微信 `GET /cgi-bin/appchat/get`（owner 优先、userlist 去重，offset 本地切片）。Telegram Bot API 没有成员列表接口，保持 `Unsupported`；钉钉 / webhook / local / custom 同样。
- **JS / 类型**：`ctx.group.listMembers({ conversationId, cursor?, limit? })` 返回 `{ members, nextCursor }`；`GroupMember` 的 `bot` / `unionId` / `title` 只在平台给值时出现。`hbot.d.ts` 新增 `GroupMemberRole` / `GroupMember` / `GroupMemberPage` / `GroupMemberQuery` 与 `GroupApi.listMembers`。
- **测试**：`hbot-core` 5 条（默认/边界、空会话/空白游标、limit 0/31、游标长度、未知角色）；`hbot-code` 4 条 `GroupSlot` 授权顺序与默认 limit，另 1 条 JS 回复映射断言平台没给的 `bot` / `title` 不会出现；`qq_send` 1 条断言两次 `GET /v2/groups/{group}/members` 的 `cursor` 和字段映射，另 1 条断言 `limit=1` 时页内切片与页尾游标切换；`platforms_http` 3 条断言飞书 `page_token` / 空名字回退 / 角色 `unknown`、Discord guild 反查 + `after` 续页、企业微信 owner 去重；`hbot-rpc` 2 条 OneBot 纯函数用例（offset 边界、`card` 优先、未知角色）与 QQ 运行时端口断言；`onebot_client` 的动作队列测试加入 `get_group_member_list`，断言 `group_id` 形状。
- **边界**：真实平台成员列表 E2E 全部未做。QQ 要求机器人为群管理员且接口是内邀能力，未获白名单返回 `11253`；Discord 需要 `GUILD_MEMBERS` 特权 intent，未开启网关会 `4014`；飞书平台会过滤机器人，且没有角色字段；OneBot / 企业微信没有平台分页，offset 只保证单页切片，不保证平台返回顺序稳定。所有平台都只做单页查询，不自动翻页、不落库。
- **闸门**：`cargo test --workspace --tests` 131 个 target，2,700 passed / 0 failed / 31 ignored；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo run -p xtask -- gen --check`（162 + 3 个文件）、`cargo run -p xtask -- deps`（19 crate / 60 边，0 violation）通过；Web `tsc --noEmit` 通过，ESLint 0 error / 6 个既有 hook warning。

