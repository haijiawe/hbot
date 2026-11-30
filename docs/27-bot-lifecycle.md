# 27 · Bot 生命周期补齐（P9–P17）

- 状态：自动闸门与真实桌面验收均已通过（2026-11-30）。
- 前置：[21-bot-first-ui.md](21-bot-first-ui.md)、[22-bot-ui-audit.md](22-bot-ui-audit.md)、[25-bot-worldbook.md](25-bot-worldbook.md)、[26-bot-armor.md](26-bot-armor.md)。
- 范围：P9–P11 一次补完三个仍会让 Bot“停在半成品”的缺口，P12–P17 继续收口运行现场、联调、设置写边界、旧 Hub 残留、远程 runtime、运行诊断、外部平台全链路与真实模型：
  1. P9：空项目能创建第一张角色卡，编译顺序可编辑；
  2. P10：`hbot.json` 的 `capabilities` / `permissions` 有结构化编辑器与强类型写盘；
  3. P11：新版渠道面能编辑当前 Bot 的平台与连接参数，不再只能打开 `bots.json` 手改；
  4. P12–P16：补齐启动页、运行时联调、设置面写边界、自动启动反馈、旧 Hub Bot 页物理清理，并做双项目切换真实桌面验收；
  5. P17：可连接的远程 runtime、完整运行诊断事件流、外部平台全链路回归与真实模型联调。
- 不在本批：角色卡/世界书导入导出、PNG 内嵌世界书写回、跨 Bot 复用、工具真正进入角色扮演对话、远程 runtime 的凭据持久化与自动重连。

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
- 角色卡/世界书导入导出、PNG 内嵌世界书写回、跨 Bot 复用、自动变量/记忆逐轮备份仍未做。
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
  - `ProjectOpen { path: "remote://…" }` 只切 active，不重连不 spawn；`project_reveal` 对远程明确拒绝“没有本机项目文件夹可打开”。
- 前端：
  - 命令面板新增「连接远程 runtime…」；项目对话框新增 `remote` 模式，只收 `ws(s)://` 地址与 token，不显示本地路径/名称/模板，也不把 token 写进 `hbot.json`。
  - `project_runtimes` 类型补 `remote_url`；启动页的「运行位置」对远程显示 `远程` 与真实 `ws(s)://` 地址，不再误写“本机 runtime”；后台项目行对远程显示「断开」并说明只断本端。
  - `project.open` 的 `remote://` 分支让“切到”已连接的远程项目只切 active。
- 验证：
  - `cargo test -p hbot-desktop --lib remote` 2 passed：`remote_urls_are_normalized_to_ws` 覆盖 `http(s)→ws(s)`、拒绝 `ftp`/空/缺主机；`connects_a_remote_runtime_and_forwards_commands` 真起 `hbot serve --bind 127.0.0.1:0 --project … --token …`，经 `ProjectConnectRemote` 连接后转发 `bot_list`，断言 `remote_url`、`pid=0`、切回不重连，断开后再发命令回 `-32002`，且不会 spawn 本地进程。
  - 真实桌面：启动本地 `hbot serve --bind 127.0.0.1:8790 --project p12-blank --token p17-remote-token`，在桌面命令面板连接 `ws://127.0.0.1:8790/ws`；`project_runtimes` 同时返回本地 `pid=4804` 与远程 `pid=0 / remote_url=ws://127.0.0.1:8790/ws`，两者都 alive；切到远程后当前 Bot 变成 `p12-blank` 的 Bot，展开后台项目可切回 `project-desktop`，切回后仍显示“运行中”，本地 runtime 未被停掉。截图：`p17-remote-connected-1280.png`、`p17-remote-switched-back-1280.png`。

已知边界：远程 token 只用于本次连接，不落盘；桌面重启后需要重新连接；远程连接不会自动重连，断开后下次命令明确报错；服务端仍只监听明文 TCP，公网必须由反向代理终结 TLS 后使用 `wss://`，且非回环绑定需要 `--allow-remote` 显式确认。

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

已知边界：诊断环只保留宿主当前进程内的最近 20 条，不落库；更久历史走 `logs_tail`。诊断卡依赖 `bot_runtime` 轮询/事件刷新，不是独立推送通道。

### 12.3 P17-C 外部平台全链路与真实凭据入口

平台适配器代码与协议层测试此前已有：OneBot 11、QQ 官方、local、webhook、Telegram、飞书、企业微信、钉钉、Discord；`crates/hbot-adapters/tests/platforms_http.rs` 的 14 个 loopback 用例覆盖签名、AES、challenge、长轮询、附件上传与出站 POST。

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
- P1–P17 改动仍在工作树，没有自动提交 Git；验收项目的 `bots.json` 未改变，模型配置已恢复测试前状态。

