# 23 Bot 正式会话（P5 / P31）设计与执行

- 状态：P5 已实现，真实桌面回归通过（2026-11-30）；P31 已扩展平台会话来源与发送者记录；Rust / Web 全量闸门通过。
- 日期：2026-11-30（P5）/ 2026-12-04（P31）
- 关联：[21-bot-first-ui.md](21-bot-first-ui.md)、[22-bot-ui-audit.md](22-bot-ui-audit.md)、[20-roleplay.md](20-roleplay.md)、[14-per-bot-process.md](14-per-bot-process.md)、[27-bot-lifecycle.md](27-bot-lifecycle.md)
- 一句话：**把启动页的“试聊”升级成写在项目里的正式会话；历史可恢复、可多会话、可改名删除，但不把 Bot 会话塞进 Agent 会话表。P31 起，平台入站与成功出站也写进同一套正式会话，并带平台来源与每条 user 轮的发送者 ID。**

---

## 1. 问题与目标

当前 `bot_chat` 是刻意的无状态接口：

- 历史由 UI 随请求带来，后端不落库；
- 刷新页面、关闭应用或切走再回来，试聊记录消失；
- 没有会话列表、重命名、删除、继续旧会话；
- 启动页“和这个 Bot 对话”无法承担长期使用。

P5 的目标：

1. 每个 Bot 可以有多份正式会话。
2. 会话落在当前项目内，跟着项目文件夹走；换项目不读别的项目的会话。
3. 刷新、重启应用、重新打开项目后，能列出会话并继续。
4. 保留现有试聊接口，避免旧调用方和角色扮演预览被破坏。
5. 不做假数据：没有角色卡就没有开场白，没有模型配置就明确报错。

**非目标（本轮不做）：**

- 不把会话写进 Agent 的 `.hbot/agent_sessions/`，也不复用 `SessionId` 类型。
- 不按平台用户拆会话：一个平台会话（私聊 / 群聊 / 频道）一份正式会话，群成员靠每条 user 轮的 `senderId` 区分（P31）。
- 不做每会话独立的 `chat` 角色扮演变量；变量仍是 Bot 级，见 §8。
- 不做云端同步、跨项目会话目录、全文搜索、导出、分支/swipe。
- 不做会话自动备份；P4 的角色扮演备份不扩展到会话。

---

## 2. 存储决策

### 2.1 位置

```text
<project>/.hbot/bot_sessions/<bot_id>/<session_id>.json
```

- 一个 Bot 一个目录，一个会话一个 JSON 文件。
- `bot_id` / `session_id` 都是 UUID 新类型，路径由类型值拼出，不接受 UI 传来的任意路径。
- 不使用全局目录；会话只属于当前项目。
- 不写进 `hbot.db`：与现有 Agent 会话的“一文件一会话、原子落盘”一致，避免为一组 UI 会话引入数据库迁移；一个项目只有一个 runtime，目录扫描足够。

### 2.2 文件格式（version 1）

```json
{
  "version": 1,
  "id": "5b2f...",
  "botId": "1111...",
  "title": "新对话",
  "createdAt": 1760000000000,
  "updatedAt": 1760000000000,
  "origin": {
    "platform": "qq",
    "kind": "group",
    "conversationId": "group-openid"
  },
  "turns": [
    {
      "role": "assistant",
      "content": "验收开场白",
      "at": 1760000000000,
      "model": "roleplay:first_mes",
      "promptTokens": 0,
      "completionTokens": 0,
      "source": "first_mes"
    },
    {
      "role": "user",
      "content": "晚上好",
      "at": 1760000000001,
      "model": null,
      "promptTokens": 0,
      "completionTokens": 0,
      "source": "platform_user",
      "senderId": "player-openid"
    }
  ]
}
```

约束：

- `version` 当前只接受 `1`；更高版本明确报“会话版本不支持”，不猜字段。
- `origin` 可选；旧文件没有该字段仍按本地试聊会话读取。有 `origin` 的文件是平台会话，`origin.kind` 只记录 `private` / `group` / `channel` / `unknown`，`conversationId` 存平台侧 `external_id`。
- `role` 只允许 `user` / `assistant`。
- `senderId` 可选，只出现在平台 user 轮；本地试聊轮和平台助手轮为 `null`。
- `title` 去首尾空白，1–60 字符。
- `turns` 只保存对话正文和回复元数据，不保存每轮的完整 `BotChatContextView`。原因：context 含 system 和全量历史，逐轮保存会让文件按 O(n²) 膨胀；实时回复的 context 仍在 `BotChatReply` 里给 UI 看，重载后只保留 model/token/source。这个取舍写进 UI 文案，不假装重载后还能看当轮提示词栈。
- 写入走 `Workspace::write_internal_file`（临时文件 + rename），不直接覆盖。删除只删单个会话文件，随后尝试删除空的 Bot 目录；失败只留下空目录，不影响读取。

### 2.3 列表与坏文件

- 列表按 `updatedAt` 降序，再按 `id` 稳定排序。
- 只扫描 `<bot_id>` 下的 `*.json`；跳过临时文件和子目录。
- 坏 JSON / 版本不支持：列表跳过并 `tracing::warn!`，不让一个手改文件把整页卡死；读取指定会话时返回明确错误，不返回空会话冒充成功。

---

## 3. 命令契约

新增 7 条命令；`bot_chat` 保留为无状态试聊/探针，不再作为正式会话的写路径。

| 命令 | 请求 | `data` |
|---|---|---|
| `BotSessionList` | `botId` | `Vec<BotSessionSummary>` |
| `BotSessionCreate` | `botId`, `title?` | `BotSessionView` |
| `BotSessionGet` | `botId`, `sessionId` | `BotSessionView` |
| `BotSessionChat` | `botId`, `sessionId`, `text` | `BotSessionReply` |
| `BotSessionRegenerate` | `botId`, `sessionId` | `BotSessionReply` |
| `BotSessionRename` | `botId`, `sessionId`, `title` | `BotSessionSummary` |
| `BotSessionDelete` | `botId`, `sessionId` | `BotSessionDeleteResult` |

### 3.1 DTO

- `BotSessionSummary`：`id`, `botId`, `title`, `createdAt`, `updatedAt`, `origin?`, `turnCount`, `lastRole`, `lastPreview`。
- `BotSessionOrigin`：`platform`, `kind`, `conversationId`。
- `BotSessionTurn`：`role`, `content`, `at`, `model?`, `promptTokens`, `completionTokens`, `source?`, `senderId?`。
- `BotSessionView`：summary + `turns`。
- `BotSessionReply`：`session: BotSessionView` + `reply: BotChatReply`。
- `BotSessionDeleteResult`：`deleted: bool`。

`lastPreview` 取最后一条 turn 正文的前 80 个字符；空会话为 `""`。这只是列表摘要，不另造内容。

### 3.2 行为

**Create**

1. 校验 Bot 存在于 `bots.json`。
2. 读取角色扮演运行时；如果存在真实 `first_mes`，按 `RegexTarget::Assistant` 改写后作为第一条 assistant turn；没有就创建空会话。
3. 标题：调用方给了非空标题就用；否则 `新对话`。
4. 立即落盘，返回完整视图。

**Chat**

1. 校验 `text` 去空白非空，长度不超过现有 `MAX_CHAT_CHARS` 的单条预算（32000 字符）。
2. 读取会话；把用户原文追加为 user turn（显示原文；角色卡 `UserInput` 正则仍在 `bot_chat` 内对实际提示词生效）。
3. 取最近 `MAX_CHAT_MESSAGES - 1` 条历史 + 本条 user，调用现有 `bot_chat::chat`；不复制模型/提示词编译逻辑。
4. 成功后才把 assistant turn 追加、更新 `updatedAt`、落盘；模型失败时**不写**用户消息，避免刷新后出现“只有提问没有回复”的半轮。
5. 会话标题仍为 `新对话` 且此前没有 user turn 时，用本条文本前 30 字符自动命名；用户改过标题不覆盖。
6. 返回完整会话视图和本轮 `BotChatReply`。

**Regenerate**

1. 最后一条必须是 assistant；否则 `-32002`。
2. 删除最后一条 assistant，保留它之前的 user 与历史。
3. 调用 `bot_chat::chat`，成功才写回新 assistant；失败保持原会话不变（实现上先构造副本，成功后替换）。
4. 返回完整视图和本轮 reply。

**Rename / Delete**

- Rename 只改标题并更新 `updatedAt`。
- Delete 删除文件；不要求 Bot 停止，因为不触碰 runtime。文件不存在时返回 `deleted:false`，不报 500。
- UI 删除前二次确认；删掉最后一个会话后自动新建一份，避免空白无入口。

### 3.3 历史长度

- 文件保留完整 turns，不在 P5 截断；模型请求只取最近 49 条 + 本次输入，沿用现有 50 条上限。
- 这样长会话仍可继续，且不会因为文件变长把单次请求无限放大。
- UI 列表只显示摘要；打开会话时一次返回全文，不另做分页。单个会话达到数 MB 时再评估分页/虚拟化，本轮不预先造复杂度。

### 3.4 平台会话写入与只读边界（P31）

平台消息不再只停在 `.hbot/hbot.db` 的 `inbound` / `outbound`。正式会话现在同时是“平台聊天记录”的投影：

- **一份平台会话一份文件**：以 `ConversationRef.external_id` 找会话，不按发送者拆。私聊里 `senderId` 是对方；群聊里所有成员进同一份，每条 user 轮带自己的 `senderId`。`origin.kind` 由 `ConversationKind` 映射为 `private` / `group` / `channel` / `unknown`。
- **入站时机**：只在 `Inbound` 去重返回 `New` 之后、入队之前写。重复投递不会重复写日记；`admit` 成功但日记失败只 `warn`，不阻断入队。
- **出站时机**：只在适配器发送成功且 `mark_outbound_sent` 成功之后写。失败、重试、死信都不写“已回复”，避免会话里出现平台没收到的话。
- **轮次形状**：入站 user 轮 `source = "platform_user"`，带平台 `senderId`；成功出站 assistant 轮 `source = "platform_reply"`，`model = null`，没有 `senderId`。
- **标题**：优先平台会话 `title`；没有就用 `平台 · external_id`，按空白折叠后截 60 字。
- **只读**：平台会话在本地试聊面板只读展示。`bot_session_chat` / `bot_session_regenerate` 对带 `origin` 的会话返回 `-32002`，文案“这是平台会话，由 runtime 自动记录；请在平台或渠道会话里回复，不能从本地试聊继续”。重命名 / 删除仍保留为本地管理操作。
- **已知缺口**：只记录有正文的入站 / 出站；图片、文件、语音等非文本消息暂不建正文轮，也不写占位。崩溃窗口落在 `admit` 成功与 journal 写入之间时，消息会重放但不会补日记。

---

## 4. UI 设计

`BotChatPanel` 升级为正式会话面板，启动页、Bot 详情、角色扮演驾驶舱共用：

- 顶部保留 `和这个 Bot 对话` 标题，新增会话工具条：
  - `选择会话` 下拉（标题 + 最后更新时间；平台会话再追加 `· 私聊 / 群聊 / 频道`）；
  - `新对话`；
  - `重命名`（内联输入，Enter 保存，Esc 取消）；
  - `删除`（`window.confirm` 二次确认）。
- 首次加载：
  1. `bot_session_list`；
  2. 有会话选最近更新的一份；
  3. 没有会话自动 `bot_session_create`。
- 平台会话：头部显示 `平台会话：<platform> · <kind>（<conversationId>）`；user 轮显示“玩家 / 平台用户 `<senderId>`”，assistant 轮显示“平台回复”；输入区替换为只读提示，重新生成禁用。从“渠道会话”切回“本地试聊”时重读会话列表，运行中新建的平台会话不需要刷新整页才能看到。
- 发送 / 重新生成期间按钮禁用，避免同一会话并发写。
- 开场白来自 Create 的真实角色卡；重载会话不会重复插入。
- 空态、读取失败、发送失败分别显示；失败保留输入，不清空。
- 窄屏下会话工具条换行，不横向溢出；不新增全局 CSS，只扩展 `bot-chat.css`。
- 删除最后一个会话后自动创建新对话；创建失败则显示错误，不留下“假空对话”。

旧 `bot_chat` 仍保留给：
- 兼容旧调用方；
- 角色扮演的纯试聊/探针场景；
- 单元测试中的无状态边界。
正式 UI 不再用它发送消息。

---

## 5. 代码落点

- `crates/hbot-core/src/ids.rs`：新增 `BotSessionId`（与 Agent `SessionId` 分开）。
- `crates/hbot-contract/src/dto/command.rs`：7 条命令 + wire 名。
- `crates/hbot-contract/src/dto/common/bot.rs`：会话 DTO。
- `crates/hbot-rpc/src/app/bot_session.rs`：文件存储、创建、读取、追加、改名、删除。
- `crates/hbot-rpc/src/app/handlers/bots.rs` + `dispatch.rs`：命令分发。
- `apps/web/src/lib/ipc.ts`、`command-registry.ts`、`hub-api.ts`、`ipc-mock.ts`：类型、wire 表、调用、浏览器 mock。
- `apps/web/src/features/bot/bot-chat-panel.tsx` + `bot-chat.css`：会话 UI。
- 生成物由 `cargo xtask gen` 重生成，不手改 `apps/web/src/generated/`。

### 5.1 当前实现（2026-11-30）

- 后端已落地 `BotSessionId`、5 个 DTO、7 条命令与文件存储；`cargo test -p hbot-rpc --lib bot_session::tests` 5/5 通过。
- `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --tests`、`cargo run -p xtask -- deps`、`cargo run -p xtask -- gen --check` 通过。
- Web 已接 `ipc.ts` / `command-registry.ts` / `hub-api.ts` / `ipc-mock.ts`；`npm run check` 通过：91 个测试文件 / 1029 个用例，首屏 JS 396340 B（预算 400000）、gzip 126581 B（预算 130000）、CSS 59241 B（预算 60000）。
- `BotChatPanel` 已改为正式会话面板：首载选最近会话、无会话新建、发送、重生成、改名、删除确认、失败保留输入；面板单测 5/5 通过。
- 旧 `bot_chat` 仍保留，但正式面板不再用它发消息。
- 前端改动后必须 `npm run build` 再重建 `hbot-desktop`：Tauri 桌面壳在构建时嵌入 `apps/web/dist`，只重建 dist 或只 reload 不会让运行中的壳换资源。本次下拉框颜色修复就是重建壳后才在真实 WebView 生效。
- 真实桌面验收（2026-11-30，Windows WebView2；项目 `project-desktop`，Bot `验收 Bot`，本地 mock 以 SSE 返回回复）：
  - 首次打开自动创建会话并写入角色卡开场白“验收开场白。”；重启桌面与 runtime 后开场白仍只有一条，不重复插入。
  - 发送“第一会话消息”落盘 3 turns，标题自动变为“第一会话消息”；新建第二会话后发送“第二会话消息”，两个会话文件互不串历史。
  - 第二会话改名为“第二会话改名”落盘；切回第一会话只显示该会话开场白与回复 1；删除第一会话后列表只剩第二会话并自动加载其历史。
  - `page.reload()` 后仍显示“第二会话改名”和完整历史；关闭桌面与 runtime 再启动后同样保留。
  - 重新生成：最后一条回复 2 被回复 3 替换，旧回复消失，开场白仍只一条，文件仍是 3 turns。
  - 模型失败：停止 mock 后发送“失败半轮测试”，界面显示 provider 传输失败并保留输入；磁盘前后都是 3 turns，没有落半轮。
  - 删除最后一个会话：旧文件被删除，自动创建新对话 `新对话`，只写入一次真实开场白；下拉框显示新对话。
  - 1280 与 390 均无横向溢出；390 实测 `.bd-main=390`、`.bd-chat-card=352`，会话下拉/重命名输入在浅色主题下为浅底深字，原生下拉不再出现黑底黑字。
  - 已知：1280 首屏先显示 Hero 与事实卡，正式会话面板在首屏下方，需要滚动；390 滚动后完整可见。这是当前启动页的信息层级，不是布局溢出。

---

## 6. 并发与一致性

- 正常路径只有 UI 一个写入者：发送/重生成期间禁用按钮，项目内一个 runtime。
- 文件写入原子；Chat 采用“先算成功、再提交文件”，模型失败不写半轮。
- 并发两个 `BotSessionChat` 仍可能后写覆盖先写；P5 不引入跨请求锁，因为锁会跨模型调用持有、把一次 60 秒的请求变成全局阻塞。文档明确这是单写入者假设；后续如出现多窗口/多客户端，再加会话级版本号或锁。
- `BotSessionChat` 沿用 `bot_chat` 的 60 秒超时和 1024 输出 token 上限。

---

## 7. 验收

**Rust**

- 存储单测：create 落盘、list 排序、get、rename、delete、坏 JSON 跳过/读取报错、标题裁剪、空会话、greeting 只插一次。
- 会话 Chat/Regenerate 的纯逻辑：历史裁剪、最后一条角色约束、失败不落半轮（用可注入的回复函数或存储层测试）。
- 命令契约：`Command::kind()` wire 名、生成物与 `CommandInputs` 对齐。

**Web**

- `BotChatPanel` 会话模式：首次自动选最近会话；无会话创建；发送后消息追加；刷新重载；改名；删除确认；删除最后一个自动新建；失败保留输入。
- mock 与 Tauri registry 覆盖 7 条新命令，`tsc` 能证明没有漏接。
- 现有 1026+ 用例不回归。

**真实桌面**

- 新建会话 → 发一条 → 关闭应用 → 重开项目 → 会话仍在，内容一致。
- 两个会话切换互不串历史；改名和删除落盘。
- 1280 与 390 无横向溢出，会话工具条可用。

**真实桌面实测（2026-11-30）**

上述三项均通过，并额外覆盖：重生成替换最后一条 assistant、模型失败不落半轮、删除最后一个会话自动新建、开场白跨重启不重复。验收环境与逐项结果见 5.1。

**闸门**

- `cargo test --workspace --tests`、`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo run -p xtask -- gen --check`、`cargo run -p xtask -- deps`。
- `apps/web: npm run check`（typecheck / IPC 无 any / 全量单测 / build / budget）。

---

## 8. 已知边界与下一批

- **角色扮演 `chat` 变量仍是 Bot 级**：同一 Bot 的不同会话共享 `.hbot/roleplay/<bot>.vars.json` 的 `chat` 作用域。P5 不改变它，避免把会话存储和角色扮演编译器绑成一次大改。P6 若要每会话独立变量，需要给 Runtime 注入会话变量并决定全局变量合并规则。
- 会话没有自动备份；删除是不可逆的文件删除，UI 必须二次确认。
- 不做会话搜索、导出、分支、swipe、跨设备同步。
- 世界书/工具/渠道编辑、首张角色卡向导仍是后续批次，不在 P5 偷跑。
