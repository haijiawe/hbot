# 06 IDE 设计（Agent-first Bot IDE）

- 状态：Draft（与 [ADR-0002](adr/0002-agent-in-rust.md)、[02 架构](02-architecture.md) 对齐）
- 日期：2026-11-16
- 一句话：**这是一个用 Agent 写 bot 的 IDE，不是“带编辑器的聊天框”。代码是唯一真源，Agent 是协作者，产物是能在任何平台上线的 bot。**

---

## 1. 产品形态与三条不变量

产品形态：本地桌面 IDE（Tauri + React + Monaco）+ 同一核心的 `hbot serve` 无头运行。

```text
┌──────────────────────────────────────────────────────────────────────┐
│ 菜单 / 命令面板 / 项目切换                        运行中：3 bots  ● │
├──────┬───────────────────────────────────────┬───────────────────────┤
│ 活动 │  编辑器（标签页 · 面包屑 · 分栏）      │  Agent                │
│ 栏   │  src/main.ts  src/lib/reply.ts  +      │  ┌─────────────────┐  │
│      │                                        │  │ 对话 / 计划      │  │
│ 资源 │  1  import { defineBot } from 'hbot'   │  │ 工具卡 / 审批    │  │
│ 搜索 │  2                                     │  └─────────────────┘  │
│ 运行 │  3  export default defineBot({         │  ┌─────────────────┐  │
│ 设置 │  4    async onMessage(ctx) {           │  │ 变更 Diff 审查   │  │
│      │  5      await ctx.reply('hi')          │  │ 文件 · 冲突提示  │  │
│      │  6    }                                │  └─────────────────┘  │
├──────┴───────────────────────────────────────┴───────────────────────┤
│ 问题 3 · 输出 · 日志 · 调试控制台                        行 5 列 12  │
└──────────────────────────────────────────────────────────────────────┘
```

三条不变量（违反任何一条就是设计错误）：

1. **代码是唯一真源。** 没有隐藏的 flow.json、没有“只存在数据库里的逻辑”。Agent 与人都改同一批文件。
2. **Agent 的每次写入必须是可审查的 Diff。** 不存在“Agent 直接改动、用户事后才发现”的路径；用户可逐块接受/拒绝。
3. **IDE 不拥有运行时真相。** 运行状态、队列深度、日志、调试暂停都来自核心事件；UI 不自己推断“应该还在跑”。

---

## 2. 布局与面板

| 区域 | 内容 | 默认 | 可关闭 |
|---|---|---|---|
| 活动栏 | Bot 工作台的八个面（首页 / 能力 / 设计文档 / 资源管理器 / 渠道 / 会话 / 作业看板 / 设置）+ Agent 开关 + 主题切换；按 bot 生命周期分五组 | 左，48px | 否 |
| 侧栏 | 五个侧栏面（能力 / 渠道 / 会话 / 资源管理器 / 设置）、整页面的清单、文件树 | 左，240–420px | 是 |
| 编辑区 | 标签页、面包屑、Monaco、分栏、Diff 编辑器 | 中，自适应 | 否 |
| Agent 栏 | 对话、计划、工具卡、审批、Diff 审查 | 右，320–560px | 是 |
| 底部面板 | 日志 / 问题 / 搜索 / 调试 / 试跑 / 设备 / 回放（七个页签） | 下，160–400px | 是 |
| 状态栏 | bot 药丸（状态 + 启停，`bot_stop`/`bot_start` 的第二个入口）、项目、分支（P1）、沙箱档、模型、队列、行列 | 底，24px | 否 |

**布局只有一个真源**：`apps/web/src/lib/layout.ts` 的 `resolveLayout()`。侧栏与 Agent 栏的宽度、折叠阈值、分隔条宽度都从它来；组件不得各自写死宽度。旧项目踩过的坑：两套布局档位、CSS Grid 与内联宽度叠加 —— 新项目不重复。

### 2.1 Bot 工作台的八个面（2026-11-21 首页收口）

活动栏是 **8 个面 + 主题切换**，按 bot 的生命周期分五组（分隔线 + `title` 里的组名）：首页 ｜ 编写（能力 / 设计文档 / 资源管理器）｜ 运行（渠道）｜ 观察（会话 / 作业看板）｜ 工具（Agent 开关 / 设置）。其中 **3 个是整页面**（首页、设计文档、作业看板）：它们要整页宽度，侧栏最大 420px 装不下，所以正文渲染在编辑区位置（由 `app/botdeck-shell.tsx` 的视图分派决定），侧栏只放清单与统计。八个面都不动右侧 Agent 栏 —— Agent 始终是同一个循环。

**首页四段**（`apps/web/src/features/workbench/home-view.tsx`，从上到下）：

| 段 | 回答 | 数据来源 |
|---|---|---|
| 身份 + 启停 | 我在做哪台 bot、它现在跑没跑、一键启停 | `bot_list` / `bot_start` / `bot_stop` + `hbot.json` |
| 能不能跑 | 六项体检：清单可用 / 入口文件 / 钩子 / 有可启动的 bot / 能力 / 渠道，每项带「去修」直路 | `lib/bot-health.ts`（清单 + `bot_list` + 入口文件源文本） |
| 现在 | 4 个数字（在跑的 bot / 在途作业 / 待回应 / 失败作业）+ 最近 6 行日志 | `bot_list` / `bot_jobs` / `bot_waits` / `runStore.logs` |
| 下一步 | 未通过项该点哪里；跑起来之后这一段自己消失 | 上两段的推导，无新请求 |

**2026-11-21 的两次减法**（用户问「为什么我的项目看起来乱」）：第一次删掉了第四个「作业」入口（底部页签）、整页日志面（筛选搬进底部工具栏）、活动栏四个镜像底部页签的按钮；第二次把 `overview` / `bots` / `runtime` 三面并进首页 —— 它们分别在回答「能不能跑」「启停」「作业几个」，而首页四段正是按这个顺序排列的，留着就是同一问题三处回答。判据见本节末的「UI 预算表」。

| 面 | 侧栏值 | 回答的问题 | 数据来源 |
|---|---|---|---|
| 首页 | `home`（整页面） | 这台 bot 是什么、能不能跑、现在在做什么、下一步点哪 | `hbot.json` + `bot_list` + `bot_jobs` + `bot_waits` + `runStore.logs` + `lib/bot-health.ts` |
| 能力 | `capabilities` | 清单声明了哪 12 项能力、HTTP 源、限额 | `hbot.json`（纯函数解析，见 `lib/bot-manifest.ts`） |
| 设计文档 | `docs`（整页面） | 项目里的 Markdown / 文本 / JSON 写的是什么、改完存哪 | `workspace.tree` 挑扩展名（`lib/doc-list.ts`）+ `fs.read` / `fs.write` |
| 渠道 | `channels` | `bots.json` 里登记了哪些平台与地址 | `fs.read` 读 `bots.json`（**不显示 token / clientSecret**） |
| 会话 | `conversations` | 已登记哪些会话、各自形态 | `bot_conversations` |
| 作业看板 | `board`（整页面） | 排队 / 运行中 / 已结束各有几条、失败的那条错在哪、谁在等回应 | `bot_jobs`（`BOARD_LIMIT=60`）+ `bot_waits`（`WAIT_LIMIT=64`），只读快照 |

七条硬约定：

1. **只显示声明层**。能力面的 ✓ 只代表 `hbot.json` 写了；装配（宿主有没有接上模型 / 设备）与授权（用户批没批）要到运行时才成立（ADR-0005 三层求交）。面板底部把这句话写出来，不让 ✓ 冒充「可以用」。
2. **凭据不上界面**。渠道面解析 `bots.json` 时压根不读 `token` / `clientSecret` 字段（`lib/bots-file.ts`），不是读到再打码。
3. **没有项目不发命令**。所有面在 `projectRoot === null` 时直接渲染提示，不发请求 —— 否则首屏状态栏会挂一条 `-32002` 红字（这正是 2026-11-21 修掉的一个真瑕疵）。
4. **不新增命令**。八面只用现有 `Command`；清单与渠道走 `fs.read`，因为核心没有「返回清单」的命令，而纯函数解析在 Web 侧能直接喂字符串测试。
5. **整页面不建第二个真相**。作业看板读 `bot_jobs` / `bot_waits` 快照（只读，不改状态）；设计文档走 `fs.read`/`fs.write`（不建文档库，因为「代码是唯一真源」，AGENTS §0.9）；首页不另存一份健康结论，只调 `lib/bot-health.ts`。浏览器 mock 里 `bot_jobs` / `bot_waits` 是演示行 —— 面板在 mock 下显示的是演示数据而不是假装连上了核心。
6. **一个能力只有一个入口**。「作业与等待」只在作业看板出现；日志只在底部面板出现；活动栏不镜像底部页签；**启停只有两个入口**（首页大按钮 + 状态栏药丸），首页侧栏的 bot 列表只负责「选」。同一件事也不许有两个名字（曾经的「运行与日志 / 运行 / 试跑」三词混用已清理：底部页签叫「日志」，bot 启停叫「启动 / 停止」，模拟入站叫「试跑」）。
7. **读不到 ≠ 不合格**。健康项里 `entrySource` 为 `null`（文件读不到）时是 `warn` 而不是 `todo`，文案写「还读不到入口」—— 界面没拿到证据就没资格判死，用户不该为了红叉去改一个其实没错的文件。

**UI 预算表**（加面/加按钮前先过这张表）：

| 面 / 区域 | 唯一职责 | 数据来源 | 允许入口数 |
|---|---|---|---|
| 首页 `home` | 这台 bot 能不能跑、现在在做什么 | `hbot.json` + `bot_list` + `bot_jobs` + `bot_waits` + 日志尾 | 1（启停另有状态栏药丸，共 2） |
| 能力 `capabilities` | 清单声明了什么 | `hbot.json` | 1 |
| 设计文档 `docs` | 项目里的 md/txt/json | `workspace.tree` + `fs.read`/`fs.write` | 1 |
| 渠道 `channels` | 平台与地址 | `bots.json` | 1 |
| 会话 `conversations` | 登记了哪些会话 | `bot_conversations` | 1 |
| 作业看板 `board` | 作业与等待的**唯一**明细视图 | `bot_jobs` / `bot_waits` | 1（底部不许有作业页签、首页不许列明细） |
| 日志（底部页签） | 运行输出 + 级别/关键词筛选 | `runStore.logs` | 1（不许有整页日志面、活动栏不许有镜像按钮） |
| 资源管理器 / Agent / 设置 | IDE 原有职责 | — | 各 1 |

判据：**任何一行写不下「唯一职责」，就说明这一面还不该存在**；两个行指向同一数据来源且角色相同 = 重复入口，必须合并。首页曾经同时存在 `overview`（能不能跑）、`bots`（启停）、`runtime`（作业数字）三面，正是被这一条合并掉的。

视觉语言与设计令牌（配色、对比度、17 条不可借用项）见 [11-ui-language-bot-workbench.md](11-ui-language-bot-workbench.md)；面本身没有组件测试，理由写在 `apps/web/src/features/workbench/README.md`。

### 2.2 视觉重做：把 Mino 的界面搬过来（2026-11-21）

用户看过第一版（只在侧栏加了六个面、外观仍是旧的深色 IDE）后明确要求：**先把 Mino 的界面整套搬过来，再改造**。于是把 `apps/web` 的外观换成 Mino 的语言，右侧 Agent 栏与底部面板的功能一行未动。

| 项 | 落地方式 |
|---|---|
| 主题 | 默认**浅色暖调**（`--bg:#f6f3ee` / 卡 `#fffdf9` / 正文 `#211a14`），活动栏底部的 ☀/☾ 按钮切深色；选择存进 `workspace-prefs` 的 `theme` 字段（`apps/web/src/lib/theme.ts` 写 `documentElement.dataset.theme`），`main.tsx` 在首帧前应用，避免深色存档闪白 |
| 令牌 | `apps/web/src/styles/theme.css` 整份重写，变量名沿用 HBot 的（`--bg/--bg-panel/--fg/--accent…`），新增 `--radius-card:18px` / `--radius-control:11px` / `--shadow-card`；正文 13px → 14px/1.55 |
| 强调色 | 拆两档：`--accent`（文字，浅底 4.69:1）与 `--accent-fill`（实底白字 5.19:1）。Mino 原色 `#e8742a` 上白字只有 **3.02:1**，不达 AA，只留给品牌渐变等图形 |
| 外壳 | 活动栏顶部品牌块（34px 橙渐变 + 白字 H）、34px 图标按钮、选中项用 `--accent-soft` 底 + `--accent` 字（去掉左侧竖条）；面容器 `.wb-page`（eyebrow / 标题 / 状态 pill / 卡片栅格） |
| 页签 | 底部面板页签改成胶囊（`border-radius:999px`，选中 `--accent-soft` 底），去掉了原来的全大写与下划线 |
| 空状态 | 编辑区与「没有打开项目」都改成 Mino 的 topbar+content 形态：eyebrow + 大标题 + 说明 + 快捷键卡片（`.wb-kbd`） |
| 编辑器 | Monaco 新增 `hbot-light` 主题；切主题走 `monaco.editor.setTheme`（只换配色，不重建编辑器，保光标与滚动位置） |
| 样式归属 | 新样式全部写在新文件 `apps/web/src/styles/mino.css`（在 `app.css` 之后 import），`app.css` 只删掉了被取代的旧工作台块与 `.welcome` 块 |

**刻意没有搬**：侧栏宽度过渡（420ms 会拖 Monaco 重排）、径向渐变光晕、`rise` 入场动画、webfont、大封面图与插画空态、`backdrop-filter` 模糊、按页面 40–200ms 逐条延迟的入场。理由仍是 [11](11-ui-language-bot-workbench.md) §4.2 的三条预算（装饰 / 动效 / 意义），这三条用户没有要求改。

判据：`pnpm --dir apps/web run check` 绿（当时 69 文件 / 843 用例，2026-11-22 04:35 复跑为 70 文件 / 854 用例）；浅深两套都能在 headless Edge 里截到（`_recovery/mino-{1,2,3}-*.png`），实测 `documentElement.dataset.theme` 随按钮切换、卡片 `border-radius:18px`、`body` 14px。首页重排后的截图是 `_recovery/face3-home.png`（上半：身份 + 六项体检）与 `_recovery/face3-home-lower.png`（下半：四个数字 + 最近日志 + 下一步），启动态是 `_recovery/face3-home-running.png`；两个整页面为 `_recovery/face2-{board,docs}.png`，底部日志筛选工具栏为 `_recovery/face2-logs-toolbar.png`（走真流程：试跑注入 → 日志落地 → 关键词筛选）。


---

## 3. 编辑器能力

### 3.1 MVP（M1 必须可用）

- Monaco，TS/JS/JSON/Markdown；每个文件一个 model，关闭标签时 `dispose()`。
- 打开、保存、全部保存、另存为；脏标记；外部修改检测（watcher 事件 → 提示“磁盘已变更/重新加载/保留我的”）。
- 标签页：切换、关闭、关闭其他、重新打开；分栏（最多 2 列）；会话恢复。
- 导航：快速打开（文件名模糊搜索）、转到定义、查找引用、符号大纲、面包屑。
- 编辑：多光标、查找/替换（当前文件）、格式化、括号匹配、自动缩进、行号、当前行高亮。
- 诊断：Monaco TS 诊断（类型/语法）+ 运行时错误（source map 映射回文件:行）+ `hbot.json` schema 校验；问题面板可点击跳转。
- 保存前检查：语法错误不阻塞保存，但运行前必须编译通过；编译错误显示在问题面板与状态栏。

### 3.2 P1

- 行内编辑（`Cmd/Ctrl+K`）：选中代码 → 自然语言 → 生成 Diff → 接受/拒绝。
- 代码动作：`Fix diagnostic`、`Explain`、`Add log`、`Wrap in try/catch`。
- 重命名符号（Monaco TS 提供）；跨文件重命名走同一套 WorkspaceEdit。
- Peek definition / Peek references；调用层级（P2）。
- 代码折叠、缩略图、空白符、自动换行开关（按语言记忆）。
- 主题：浅色/深色/跟随系统；字体与字号可调。

### 3.3 明确不做

- 扩展市场、任意 VS Code 插件、npm 依赖安装。
- 远程开发 / SSH 工作区（P2 再评估）。
- 终端（MVP 不做；命令通过 Agent 的 `run_command` 与审批执行）。
- Git 图形界面（P1 可做最小“变更列表 + 提交”，不做分支图谱）。
- Vim 模式（Monaco 可开，P1 作为设置项，不自己实现）。

---

## 4. 项目与文件模型

### 4.1 多文件项目

```text
<project>/
  hbot.json            # 清单：name、entry、platform、permissions、limits
  tsconfig.json        # 由创建项目时生成，给 Monaco 用
  src/
    main.ts            # 入口（默认）
    handlers/          # 事件处理
    lib/               # 纯函数与工具
  vendor/              # 可选：项目内手写/粘贴的纯 JS 模块，无 npm
  hbot.d.ts            # 宿主 API 类型（核心生成，勿手改）
  .hbot/               # 运行数据、日志、编译缓存（gitignore）
    hbot.db
    logs/
    build/
```

**模块规则（硬）**：

1. 只允许**相对路径 import**（`./x`、`../lib/y`）。禁止裸包名（`import x from 'axios'`）——运行时不装 npm。
2. `vendor/` 下的 `.js`/`.mjs` 允许被相对导入；不得有 `package.json` 依赖解析。
3. 不支持 `require`、`import()` 动态导入、`eval`、`new Function`。
4. 循环 import 由模块系统按 ES 语义处理；不额外禁止，但 lint 警告。
5. 入口由 `hbot.json` 的 `entry` 指定，默认 `src/main.ts`；入口必须 `export default defineBot({...})`。
6. 每个文件独立 SWC 去类型 + source map；QuickJS 模块加载器按需解析依赖。
7. 类型检查只在 WebView 的 Monaco 里做；运行时不做类型检查。

### 4.2 文件操作

- 创建/重命名/删除/移动前检查路径：必须在项目根内、不能是 `.hbot/`。
- `hbot.d.ts` 是**核心生成物**：UI 置只读，Agent 工具层拒写（`workspace` 层不拦，否则生成器自己写不了）；被外部改坏时下次启动重新生成。
- 重命名文件时重写相对 import（Monaco 的 TS 服务给 edits；核心落盘前二次校验）。
- 删除文件进入“待确认”状态，不直接进回收站；项目内 `.hbot/trash/` 保留 7 天。
- 二进制/超大文件（>2MB）只读，不在 Monaco 打开，提示用外部工具。
- 所有写盘走核心的 `fs.write`（原子写：tmp → fsync → rename），UI 不直接写磁盘。

---

## 5. Agent 集成

### 5.1 对话与上下文

- Agent 栏是唯一对话入口；每个项目一个会话列表，会话可重命名/删除。
- 上下文 chip：`@file`、`@folder`、`@selection`、`@diagnostics`、`@logs`、`@platform-docs`；用户可见、可移除。
- 默认上下文：当前打开文件 + 选区 + 相关诊断 + 项目 `hbot.json` + `hbot.d.ts` 摘要；不自动灌整个仓库。
- 计划：需要多步时先出计划（可编辑、可跳过步骤），执行中逐步更新状态。
- 工具卡：每个工具调用一张卡（读/写/命令/运行/搜索），显示参数摘要、结果摘要、耗时、可展开。
- 审批：写项目外、执行命令、联网、危险操作必须弹审批；审批键 = `(工具, 规范化参数/路径, 沙箱档)`；“总是允许”只对**当前完整动作**生效。

### 5.2 写入与 Diff

- Agent 的写操作统一走 `workspace.applyEdit`：生成 `WorkspaceEdit`（文件、范围、替换文本），先算 Diff，再让用户逐块接受/拒绝。
- 用户未保存的缓冲区有改动时：Agent 编辑基于**磁盘版本**还是**缓冲区版本**必须显式选择；默认基于缓冲区（避免覆盖用户正在写的内容），并在 Diff 上标注“包含未保存修改”。
- 冲突：Agent 生成 Diff 后用户又改了同一范围 → 拒绝自动应用，提示重新生成或手工合并。
- 应用后：保存文件、触发编译、把编译/诊断结果回灌给 Agent（一轮内自动修复，最多 2 次）。
- 撤销：Agent 的一次应用 = 一个 undo 组，`Cmd/Ctrl+Z` 整组回退。

### 5.3 行内编辑与快捷动作

- `Cmd/Ctrl+K`：选区 + 指令 → Diff 预览 → 接受/拒绝。
- 问题面板每条诊断有 `Fix`（把诊断 + 文件范围发给 Agent）。
- 运行失败有 `Ask Agent to fix`（附错误、栈、最近日志）。
- 日志行有 `Explain this log`。

### 5.4 禁止

- Agent 不得在用户未确认时删除文件、改 `hbot.json` 权限、执行项目外写、执行命令。
- Agent 不得把密钥写进代码或日志；上下文里的密钥一律脱敏。
- Agent 不得“声称已运行”而没拿到运行结果；工具结果必须来自真实调用。

---

## 6. 运行与调试

### 6.1 运行

- 运行面板：选择 bot（一个项目可有多 bot 配置）、平台适配器、启动/停止、状态、队列深度、最近错误。
- 本地试跑：平台选 `local`（`bots.json` 里 `"platform": "local"`）即可在**不连任何真实平台**的情况下启动 bot，注入一条消息就能跑刚生成的代码；回复不会真的发出去，只以 `[reply] <文本>` 写进日志面板。
- Mock 事件：选择平台模板（群消息/私聊/按钮回调/定时），填字段，注入到当前 bot；用于不连真实平台的自测。
- 日志：底部面板流式显示，按级别过滤；点击栈帧跳到源码；内存里保留最近 10,000 行（`apps/web/src/stores/run-store.ts:21` 的 `MAX_LOG_LINES`），**超出直接丢弃最旧行**（不是"落盘"——日志本来就已经在 SQLite 的 `logs` 表里，要看更早的用 `logs_tail` 回读；首屏另从库里补读 500 行，那是 `LOG_TAIL_LIMIT`，与内存上限无关）。**渲染侧已窗口化（2026-11-20，`3ded642`）**：`run-log.tsx` 只渲染可视区 + 上下各 `LOG_OVERSCAN` 行，行高固定为 `LOG_ROW_HEIGHT`、行用绝对定位摆位，窗口边界由纯函数 `visibleWindow()` / `logWindow()`（`apps/web/src/lib/log-window.ts`，`features/run/run-log-virtual.ts` 只剩 re-export）算出，10,000 行时 DOM 里只有几十个 `<li>`。代价写在 `run-log.tsx` 头注释里：单行不换行、超长消息行内截断（全文仍在 DOM 文本与 `title` 里）。（历史上还有一个整页面日志面，已于 2026-11-21 删除：日志只在底部面板出现，见 §2.1 的「UI 预算表」；它的筛选能力已搬进底部工具栏 `features/run/run-log.tsx` + `lib/log-filter.ts`。）store 归约仍是 O(n²)（实测 10,000 条 104–167 ms，见 §13），**浏览器帧时间与 300 MB 内存门槛仍没有测量过** —— 窗口化只把「DOM 节点数」这一项从 O(行数) 降到 O(可视行数)，不等于已经达标。
- 运行结果：每条 mock 事件的输出（回复文本、API 调用、耗时）显示在“运行”页，可复制为测试用例。

### 6.2 调试（MVP：源码级插桩，不是 V8 Inspector）

为什么不用 V8 Inspector：QuickJS 没有可用的断点调试接口，换 `deno_core` 会把每个 bot 的内存从 MB 级推到几十 MB，违背“多 bot 常驻”的目标。

方案：**debug build = 插桩 build**。

```text
源码 --SWC strip--> AST --插桩--> 每个语句前插入 __hbot_trace(fileId, line, col, scopeSnapshot)
                                        │
QuickJS worker 执行到 __hbot_trace ──────┤
                                        ├─ 无断点：立即返回（开销极小）
                                        └─ 命中断点：阻塞 worker，发 debug.paused
                                                   UI 显示文件/行/局部变量
                                                   UI 发 resume/stepOver/stepInto/stepOut
```

- 断点：行断点、条件断点。条件是一段 **JS 表达式，在 isolate 的 JS 侧求值**（`new Function` + `with(scope)`），**不是**受限求值器 —— 那里才有 `ctx`、局部变量与模块作用域。两条反直觉但实测成立的行为必须写进 UI 提示：① 条件里**能调宿主函数**（`ctx.reply()` 会真的发消息）；② 条件里给名字赋值不生效（scope 是快照），但改对象属性会真生效。坏条件/抛错/引用不存在的名字一律当"没命中"、同一行只 warn 一次、绝不打断 handler；不支持 `await`。
- 步进：`stepOver` 用插桩深度判断；`stepInto` 进入被调函数的下一个 trace；`stepOut` 回到上一层深度。
- 变量：插桩时按作用域收集**可 JSON 序列化**的局部变量；不序列化函数/循环引用/超大对象（显示 `<unserializable>`）。
- 调用栈：插桩维护逻辑栈（文件、函数名、行），不依赖引擎栈。
- 不支持（MVP 明确写进 UI）：`eval`/watch 任意表达式、原生 async 栈、DOM、性能剖析。
- 性能：debug build 允许 2–5× 变慢；release build 不含插桩。同一份源码，两种编译产物；UI 明确标注“调试模式”。
- 错误：release 错误用 source map 映射；debug 错误带逻辑栈。

### 6.3 测试与回放

- 每个项目可有 `tests/*.test.ts`（用宿主提供的 `test` API，不装测试框架）；运行面板可跑单条/全部。
- 回放：从 `inbound` 选一条历史事件，用当前代码重跑，输出与当时对比（Diff）；用于“改完有没有变好”。
- 录制：把一次 mock/真实会话保存为 fixture，供回归测试。

---

## 7. 搜索、诊断、重构

- 全局搜索：Rust 侧 `ignore` + `grep-searcher` 流式返回；支持正则、大小写、包含/排除 glob；结果按文件分组，点击跳转；替换前预览全部命中。
- 诊断来源：Monaco TS、`hbot.json` schema、编译错误、运行时错误、lint（Biome 规则子集，仅提示）。
- 重构：重命名符号、提取函数（P1）、移动文件并重写 import（P1）。
- 索引：文件树与符号索引在内存；项目 <5,000 文件不做持久化索引，启动时流式扫描。

---

## 8. 状态、命令与持久化

**一个命令入口**：UI 所有动作都是 `dispatch(command)`（与核心同一套 Command DTO，经 Tauri IPC 或 WS）。UI 内部快捷动作也走命令，不直接改多个 store。

Store 划分（Zustand，三个，不交叉写）：

| store | 拥有 | 不拥有 |
|---|---|---|
| `workspaceStore` | 项目、文件树、标签、脏状态、布局、搜索结果 | 运行状态、Agent 对话 |
| `agentStore` | 会话、消息、工具卡、审批、Diff、计划 | 文件内容（只读引用） |
| `runStore` | bot 状态、队列、日志、调试会话、回放 | 文件与布局 |

跨 store 只通过**事件**（`bot.status`、`diagnostics`、`agent.diff`）与**命令**协作；禁止一个 store 直接调另一个的 setter。旧项目 19 个 flow slice 互相编排的复杂度，不在新项目重演。

持久化：

- 会话恢复：打开的标签、光标位置、布局、侧栏状态 → 本地 `settings`（核心）或 IndexedDB；崩溃后恢复。
- 未保存缓冲区：IndexedDB journal，节流 500ms；下次启动提示恢复。
- 项目切换：先 `flush` 当前缓冲区与 Agent 进行中的写入，失败则阻塞切换并提示。

---

## 9. 性能预算（IDE 侧）

| 指标 | 预算 | 测量 |
|---|---|---|
| 按键到屏幕 | < 16ms（p95） | 输入延迟基准 |
| 打开 1MB 源码 | < 150ms | 冷/热各一次 |
| 20 个标签内存 | UI 进程 < 300MB | 任务管理器/进程采样 |
| 全局搜索首屏 | < 1s（10,000 文件，流式） | 固定夹具 |
| TS 诊断 | < 500ms（单文件保存后） | Monaco 回调计时 |
| 项目启动到可编辑 | < 1.5s | 冷启动 |
| 日志吞吐 | 10,000 行不卡 UI | 环形缓冲 + 固定行高窗口化（**无批量归约**） |
| Diff 渲染 | 5,000 行 < 200ms | 虚拟化 |

**这两行的现状（2026-11-16 实测，别读成已经达标）**：

- 「日志吞吐」只测到了 store 归约那一半：灌 10,000 条约 **104–167 ms**（10–17 µs/条），满缓冲再追加 1,000 条为 **32–61 µs/条**（比填充期慢 3–4×，因为 `appendLine` 每次整段拷贝，`apps/web/src/stores/run-store.ts:57-61`，是 **O(n²)**）。渲染侧已窗口化（`3ded642`，`run-log.tsx` 只渲染可视区 + `LOG_OVERSCAN`，窗口由 `run-log-virtual.ts` 的 `logWindow()` 算），但**浏览器帧时间与 300MB 内存门槛都还没有测量** —— 窗口化降低的是 DOM 节点数，不是已经量过的帧时间。
- 「Diff 渲染」标的「虚拟化」也还没做：`diff-card` 是逐行渲染。
- O(n²) 目前不是瓶颈（bot 日志是低频的），但**上限一旦调大或日志变成高频就会二次方恶化**；真要动就换成带游标的定长缓冲，别在这条路径上加"看起来更快"的批处理。

超预算的处理顺序：虚拟化 → 减少重渲染 → Web Worker → 降级功能（不做“假装很快”）。

---

## 10. 快捷键（MVP）

| 动作 | Windows/Linux | macOS |
|---|---|---|
| 命令面板 | `Ctrl+Shift+P` | `Cmd+Shift+P` |
| 快速打开文件 | `Ctrl+P` | `Cmd+P` |
| 全局搜索 | `Ctrl+Shift+F` | `Cmd+Shift+F` |
| 保存 / 全部保存 | `Ctrl+S` / `Ctrl+Alt+S` | `Cmd+S` / `Cmd+Alt+S` |
| 行内编辑 | `Ctrl+K` | `Cmd+K` |
| 运行 bot | `Ctrl+Enter` | `Cmd+Enter` |
| 停止 | `Ctrl+.` | `Cmd+.` |
| 切换 Agent 栏 | `Ctrl+Shift+A` | `Cmd+Shift+A` |
| 问题面板 | `Ctrl+Shift+M` | `Cmd+Shift+M` |
| 下一个/上一个问题 | `F8` / `Shift+F8` | 同 |
| 格式化 | `Shift+Alt+F` | `Shift+Option+F` |

快捷键表是唯一真源：`apps/web/src/lib/keybindings.ts`；命令面板从同一张表生成。

---

## 11. 可访问性与 i18n

- 键盘可达：所有面板、标签、Diff 操作可纯键盘完成；焦点环可见。
- 对比度：正文 ≥ 4.5:1；不只用颜色表达状态（运行/错误带图标与文字）。
- 屏幕阅读器：按钮有 `aria-label`；实时日志用 `aria-live="polite"`，错误用 `assertive`。
- i18n：UI 文案走 `t()`；中英两套；代码与日志不翻译。默认跟随系统，可设置。

---

## 12. 与旧项目的关系（只取教训，不搬代码）

**值得保留的做法**：

- Monaco 集成、TS 诊断、布局单一真源、面板懒加载（首屏只加载当前面板）。
- “问题 → 修复”的闭环、日志点击跳源码。
- 保存前校验、原子写、外部修改提示。

**明确不重复**：

- 19 个 flow slice 的跨 store 编排；一个动作改 4 个 store。
- 编辑器/画布双真源；图存在 JSON、逻辑存在另一处。
- 一个组件 600 行、一个文件 2,000 行的“功能堆叠”。
- 用 `any` 和空 catch 换速度；IDE 的状态机必须显式。

---

## 13. 验收清单（M1/M3 出口）

- [ ] 新建项目 → 文件树出现 `hbot.json`、`src/main.ts`、`hbot.d.ts`、`tsconfig.json`。
- [ ] 打开/编辑/保存/全部保存；外部改动提示；崩溃后恢复未保存缓冲区。
- [ ] 快速打开、全局搜索、问题面板、转到定义可用。
- [ ] Agent 从一句话生成多文件 bot；每个文件写入都有 Diff；可逐块接受/拒绝；冲突有提示。

> 现状（2026-12）：`project_create` 已能让 Agent 用 preset/template 生成完整可运行项目，
> 但项目脚手架是**一次审批**、不逐文件走 Diff；且为保护未保存缓冲区和当前 Agent 回合，
> Agent 只生成不自动打开。生成成功后 Agent 栏会出现「项目已创建 / 打开项目」卡片，
> 用户点击才走 `project.open`（先 flush 未保存缓冲区），也可直接忽略。任意文件改写仍走 Diff。
- [ ] 运行 mock 事件，看到回复与日志；错误栈可点击跳转。
- [ ] 调试：行断点命中、查看局部变量、step over/into/out、resume；release 构建无插桩。
- [ ] 20 标签 + 10,000 行日志下，按键与滚动无明显卡顿；达到第 9 节预算。
- [ ] 关闭窗口/切项目不丢未保存内容；重新打开恢复到上次布局。

---

## 14. 未决

1. 多文件模块加载器用 QuickJS 原生 ES module loader，还是编译期打包成单文件？前者保留文件边界，后者实现简单；S1 实测后定。
2. 插桩调试的变量快照开销与作用域覆盖度；若太重，退化为“断点 + 日志点 + 调用栈”，不显示局部变量。
3. `vendor/` 是否允许第三方纯 JS（许可证与安全审查）；MVP 只允许用户自己粘贴的代码。
4. Git 集成做到什么程度（只读状态/提交/分支）；MVP 不做。
5. 多窗口/多项目并行；MVP 单窗口单项目。