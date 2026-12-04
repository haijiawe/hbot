# 31 前端 UI/UX 功能地图与逐项打磨清单

> 日期：2026-12-04
> 范围：`apps/web`（React 19 + TypeScript + Vite + zustand + Monaco）
> 状态：盘点完成；**01 全局壳与导航、02 工坊·蓝图页、03 启动台·当前 Bot、04 工坊项目框架、05 Bot 工作台 + 工作窗口、06-A 启动台·巡检页、06-B 启动台·运行日志页、06-C 启动台·平台接入页、06-D 启动台·能力中心、06-E 启动台·角色库 / 宿主设置 / 作业看板 / 设计文档、06-F 工坊·Bot 工作台、06-G 工坊·模板库、06-H 工坊·角色库、06-H.1 角色库收口、07 工坊专业面 A 已完成**，06-I–11 其余批次待逐批进行（07 已完成，08–11 待做）。
> 目的：先把真实页面、入口和状态盘清楚，再按功能一个一个打磨，避免大拆大改。

## 1. 统计口径

以当前代码的真实路由和组件为准，不以 README 的旧清单为准：

- **1 个根壳**：`BotDeckShell`。
- **4 个壳内视图**：`hub`（启动台）、`studio`（Bot 工坊）、`project`（工坊项目）、`code`（代码子工作区）。
- **2 个顶层模式**：`run`（启动/运行现场）与 `dev`（开发/工坊）。
- **9 个启动台页面**：当前 Bot、巡检告警、运行日志、平台接入、能力中心、角色库、宿主设置、作业看板、设计文档。
- **3 个工坊入口页**：Bot 工作台、模板库、角色库。
- **13 个工坊工作面**：工作窗口、Bot 本体、蓝图、角色扮演、能力、渠道、会话覆盖、玩家数据、编排、评测、发布、观测、工程。
- **7 个代码底部工具**：日志、问题、搜索、调试、试跑、设备、回放。
- **代码编辑区**：Monaco 编辑器、标签条、文件树、内联编辑。
- **3 个跨页面覆盖层/协作面**：Agent 栏、命令面板、项目新建/打开对话框。
- **全局能力**：主题、快捷键、URL 状态与前进后退、未保存离开守卫、会话恢复、最近项目自动重开、错误边界、状态栏通知、窄屏抽屉。

按用户可操作的“功能面”粗算约 40 个。当前主要问题不是“功能不存在”，而是**入口语义、信息层级、视觉密度、命名一致性**。

## 2. 启动台（9 页）

| # | 页面 | 用户能做什么 | 初步 UX 判断 |
|---|---|---|---|
| 1 | 当前 Bot | 看当前 Bot 身份/运行态/KPI、宿主进程指标、Bot 列表、最近日志；直接启停；与当前 Bot 对话；后台运行项目入口 | 03 已把摘要压成 4 格高信号事实，空对话补可点开场句；首屏顺序为身份/状态/动作/对话 |
| 2 | 巡检告警 | 看异常 Bot、确认/静默告警、启动未运行 Bot、跳运行日志 | 06-A 已把结论卡/未处置 KPI/巡检表提到设置前；设置折叠；表格 9→7 列；窄屏首屏可见明细 |
| 3 | 运行日志 | 实时日志、级别/关键词筛选、跟随底部 | 与工坊“观测”、代码“日志”同源；三处入口语义需要统一或明确分工 |
| 4 | 平台接入 | 平台目录、适配器连接状态、平台能力说明 | 06-C 已修运行态误判、连接徽章、指标矩阵和渠道入口；真实多平台矩阵待实际适配器复核 |
| 5 | 能力中心 | 声明/授权/装配、项目功能包、Bot 默认、运行时插件、平台目录、Agent 工具；编辑 `hbot.json` | 06-D 已修长清单裁切、默认页声明/未声明分层、窄屏四列表转卡片、刷新入口收敛到页头；能力页不再把“声明”画成“运行时可用” |
| 6 | 角色库 | 6 个角色卡目录、编辑人设、写回 Bot / 填入 Agent 草稿 | 06-E 已把启动台口径改成“运行侧选角色”：返回启动台、说明不改模板库/模型/工具；切目标 Bot 清空“已写回”，筛选改 `aria-pressed`，390 页头纵向堆叠、触控 34px |
| 7 | 宿主设置 | 外观/主题、启动行为、本地指标、模型/沙箱/API key/命令白名单、关于 | 06-E 已取消外层卡片固定高度，四档都由页面统一滚动；主题收进“外观”分组；标题、侧栏、顶栏统一为“宿主设置”，并删掉不存在的“设备设置”承诺；390 表单/按钮触控 34px。设备授权仍在代码工作区的设备面板 |
| 8 | 作业看板 | `bot_jobs` / `bot_waits` 只读看板、按 Bot 筛选 | 06-E 已把等待行从灰字改成独立状态标签（等待中 / 已超时 / 已回应），范围与会话拆到下一行；390 页头“刷新”提到 34px。仍保持只读快照 + 手动刷新，不新增筛选/自动刷新 |
| 9 | 设计文档 | 文档列表、正文编辑、未保存确认、保存 | 06-E 已补上真实文档清单入口，改成“左清单 + 右编辑器”两栏；编辑器随容器伸展，1440/1920 不再只占 409px 高留大片空白，≤980 上下堆叠，≤620 触控 34px |

## 3. 工坊（3 个入口 + 13 个工作面）

### 3.1 入口页

| # | 页面 | 用户能做什么 | 初步 UX 判断 |
|---|---|---|---|
| 1 | Bot 工作台 | 看当前 Bot 身份/状态、启停、内容/能力/交付/工程入口、右侧文件与项目摘要 | 06-F 已修 1440/1024 内容列被 Agent 栏压窄时侧栏掉到 13 张卡之后：660–900px 内容列改为 232px 窄侧栏 + 双列主卡，侧栏与主列同顶；1920/820/390 保持原布局 |
| 2 | 模板库 | 11 个模板、从模板创建真实项目、看能力/技术栈说明 | 06-G 已按内容宽度排 4/3/2/1 列：1440/1024 从 `2×360/342` 改为 `3×236/224`，页面 `1538→1099`；820/768 从 1 列改为 2 列，页面 `2678/2694→1543/1598`；390 页头不再挤成窄柱。原型/文本骨架文案保留，不粉饰能力边界 |
| 3 | 角色库 | 6 个角色卡、编辑人设、写回当前项目 | 06-E 已区分两侧语义：工坊是“编角色/改当前 Bot 人设”，启动台是“运行侧选角色”；两侧共用组件，但返回文案与说明不同。06-H 只把工坊侧改成 1440/1024 三列、820/768 双列，启动台侧通过 `data-surface='hub'` 保持原布局；06-H.1 工坊侧补搜索、短屏密度和写回确认，1024/820/768/600 首屏零滚动，启动台仍 `2×360 / 1×362` |

### 3.2 工坊项目页框架

| 元素 | 现状 | 初步 UX 判断 |
|---|---|---|
| 面包屑 + 项目头 | 项目名、路径、文件数、Bot 数、清单/入口/健康徽章、启停/切换项目/代码编辑 | 04 已把内容容器 ≤620px 的项目头改为上下两段，三个动作保持一行；宽屏仍是左信息右动作 |
| 六步 stepper | 需求 → 蓝图 → 生成 → 校验 → 试跑 → 发布 | 02 已改为只读进度条；项目页不再用六步按钮抢主操作 |
| 13 个工作面 tabs | 工作窗口、Bot 本体、蓝图、角色扮演、能力、渠道、会话覆盖、玩家数据、编排、评测、发布、观测、工程 | 04 已按容器宽度分档：宽屏全平铺带图标；≤1040 去图标单行；≤680 保留 8 个 + “更多工作面”；≤560 保留 4 个 + “更多工作面”；390 不再横向滚动 |
| 侧栏组合入口 | “蓝图 / 能力 / 工程”“评测 / 发布 / 观测” | 01 已拆成 6 个直达工作面，带 active 与 `aria-current` |

### 3.3 13 个工作面

| # | 工作面 | 用户能做什么 | 初步 UX 判断 |
|---|---|---|---|
| 1 | 工作窗口 | 项目状态、健康检查、Bot 登记、Agent 运行账本、人工工单、计划/产物/校验/自动摘要、工程摘要 | 10 张卡片纵向堆叠，首屏只看到状态/健康；关键动作和异常容易被压到下方，需分区/锚点 |
| 2 | Bot 本体 | 模型、密钥、人设、知识源、工具策略 | 与宿主设置、渠道有重叠；需要清楚区分“这个 Bot”与“这台宿主” |
| 3 | 蓝图 | 清单摘要、能力声明、权限与预算、brief 编辑、Bot 映射 | 02 已改为“左侧只读推导 + 右侧项目元数据编辑”；首屏可改简述/验收，390 编辑卡前置 |
| 4 | 角色扮演 | 角色卡/世界书/记忆/变量/提示词、摘要、试聊、备份、导入导出 | 功能最丰富、状态最复杂；长世界书、无 Bot、未启用、窄屏都要单独核 |
| 5 | 能力 | 声明/授权/装配、项目功能包、Bot 默认、运行时插件、平台目录、Agent 工具 | 与启动台能力中心同源；两处 tab 名称和顺序应一致 |
| 6 | 渠道 | `bots.json` 渠道列表、连接编辑、平台凭据/白名单 | 凭据类表单需要更强分组、字段说明和错误定位 |
| 7 | 会话覆盖 | 本会话功能包覆盖、会话列表、配置 JSON | 概念抽象，需要解释“覆盖谁、优先级是什么” |
| 8 | 玩家数据 | RPG 玩家数据面 | 专用面，需核无 Bot、空数据、选择 Bot 后的刷新 |
| 9 | 编排 | 作业与等待看板 | 名称承诺“编排”，实际是队列查看；建议改名“作业队列”或明确不是流程画布 |
| 10 | 评测 | 知识评测 + 回放与夹具 | 两个任务放一页；操作区、结果区、历史记录需要更清楚的分区 |
| 11 | 发布 | 发布前检查、本地版本、发布/回滚/部署 | 高风险动作多；当前用 `window.confirm`，可升级为应用内确认，禁用理由要显眼 |
| 12 | 观测 | 运行日志 | 与启动台“运行日志”、代码“日志”三处重复 |
| 13 | 工程 | 项目文件清单、打开代码编辑 | 与文件树重复；更适合做“项目结构概览”，而不是第二个文件树 |

## 4. 代码工作区

| # | 功能 | 用户能做什么 | 初步 UX 判断 |
|---|---|---|---|
| 1 | 编辑器 | Monaco、标签、脏标记、保存/全部保存、关闭/重开、内联编辑 | 目前空态只有快捷键，空间利用率低；可补最近文件/项目摘要 |
| 2 | 文件树 | 展开目录、选中文件、新建/重命名/删除 | 与“工程”面重复；需明确哪个是主入口 |
| 3 | 搜索 | 全局搜索/替换、大小写/正则/全词、跳转行列 | 与命令面板的“快速打开”是两种搜索，需要在文案上区分 |
| 4 | 问题 | 诊断列表、按文件分组、快速修复 | 计数徽标已有；空态和修复不可用原因要更直白 |
| 5 | 调试 | 断点/日志点、调用栈、变量、继续/单步 | 只在代码态出现；需核窄屏和底部面板高度不足时的布局 |
| 6 | 设备 | 截图/OCR/输入/窗口/剪贴板、临时授权、审计 | 权限概念重；需要把“声明 → 宿主开关 → 限时会话”画成一条清晰链路 |
| 7 | 回放 | 选 Bot/时间范围、原回复/新回复对比、夹具 | 与评测页“回放与夹具”重复；两处入口需分工 |
| 8 | 试跑 | 启动 Bot、输入模拟消息、看回复 | 适合本地验证；需核“未启动/无回复/日志缺失”的空态 |
| 9 | 底部面板 | 7 个页签、计数、拖拽高度、暂停点 | 侧栏工具顺序与底部页签顺序不一致（侧栏搜索在前，底部日志在前），需要统一 |
| 10 | Agent 栏 | 新会话、历史会话、流式进度、工具调用、审批卡、Diff 卡、建议 chips、token/费用、跳到最新 | 常驻占宽；空会话时长说明偏多，可换成更短的任务引导；消息正文目前是纯文本，代码块可读性弱 |
| 11 | 命令面板 / 项目对话框 | 命令检索、文件快速打开、新建/打开项目、目录浏览 | 属于全局效率入口；需核焦点陷阱、空结果、错误提示和窄屏 |

## 5. 全局壳与跨页面能力

| # | 能力 | 现状 | 初步 UX 判断 |
|---|---|---|---|
| 1 | 顶栏 | 模式、面包屑、页面标题、命令面板/侧栏/Agent 开关、打开/新建项目、代码态保存/启停 | 部分动作在顶栏、侧栏、页面头三处重复；需要“一个动作一个主入口” |
| 2 | 侧栏 | 启动导航、工坊导航、代码工具 + 文件树 | 组合入口不落 surface；部分项无 active 态；代码态“文件”按钮是静态 active |
| 3 | 状态栏 | 当前 Bot/文件、运行状态、错误/通知、runtime 模式 | 26px 高，信息密度合适；错误和通知同时出现时需核优先级 |
| 4 | 主题 | 系统/浅色/深色，跟随系统 | 令牌体系完整；部分页面 9–10px 字号在浅色/深色下都偏小 |
| 5 | 快捷键 | 命令面板、快速打开、保存、标签切换、运行/停止、Agent、底部面板、调试单步 | 功能齐；需要一份“当前页面可用快捷键”的就地提示 |
| 6 | URL / 前进后退 | 查询串是页面状态唯一真源，切换前有未保存守卫 | 设计正确；需核非法值回退、取消后退时地址恢复 |
| 7 | 会话恢复 | IndexedDB 持久化、同项目恢复、最近项目自动重开 | 需核失败提示、恢复中状态、跨项目切换 |
| 8 | 响应式 | <760px 侧栏/Agent 变抽屉，互斥，Esc/遮罩关闭 | 方向正确；390 下 13 个 surface tabs 横向滚动没有可见提示 |
| 9 | 空/加载/错误态 | 各页面大多有 loading/empty/error，壳有 ErrorBoundary | 多数是纯文字，缺“下一步动作”；需要统一空态组件和错误恢复入口 |
| 10 | 无障碍 | `:focus-visible`、`aria-*`、reduced-motion、axe 基线已有 | 需要逐页核 tab 顺序、焦点陷阱、表格/看板语义和 200% 缩放 |

## 6. 已确认的 P0 问题

按“影响所有页面 / 有明确错误语义 / 改动可控”排序：

1. **侧栏组合入口不落目标 surface**
   `apps/web/src/app/botdeck-sidebar.tsx:301-315`：`会话覆盖` 有 `onSurface('conversations')`，但 `蓝图 / 能力 / 工程` 和 `评测 / 发布 / 观测` 都只调用 `onProject()`。用户点“评测”可能落在上次停留的“工作窗口”，且侧栏没有 active 态。

2. **13 个 surface tabs 的拥挤**
   `apps/web/src/features/studio/studio-pages.tsx:86-100` 定义了 13 个面；`hub-pages.css:1244-1291` 只做了 `flex-wrap` 和 620px 以下横向滚动。1024 会折成两行，390 只能横向滑，没有“更多”入口。

3. **字号偏小**
   项目页/工作面 tabs/元信息大量使用 `9px`、`10px`（如 `hub-pages.css:1165-1240` 附近）。在 1920 截图中可读性明显弱于正文 14px；需要统一最小字号和层级。

4. **同名/近义入口重复**
   - 日志：启动台“运行日志”、工坊“观测”、代码“日志”。
   - 作业：启动台“作业看板”、工坊“编排”。
   - 能力：启动台“能力中心”、工坊“能力”。
   - 角色：启动台“角色库”、工坊“角色库”。
   - 设置：启动台“宿主设置”、工坊“Bot 本体”。

5. **工作窗口是 10 张卡的长滚动**
   `WorkbenchSurface` 把项目状态、健康、Bot 登记、账本、工单、计划、产物、校验、自动摘要、工程摘要全部纵向堆叠；首屏只能看到前两块，关键动作和异常在下方。

6. **文档与代码不一致**
   `apps/web/src/README.md` 仍写“13 个功能面板”，实际 `src/features` 有 20 个目录；`StudioHome` 的 overview 分支在 `BotDeckShell` 的当前路由下不会渲染。这些不影响用户点击，但会让后续维护和盘点失真。

## 7. 建议的逐项打磨顺序

原则：先修“所有页面都会经过”的壳和导航，再修高频首屏，最后做专业面和辅助工具；每次只动一个批次，改完给真实页面证据和测试结果。

| 批次 | 范围 | 目标 | 验收 |
|---|---|---|---|
| 01 | 全局壳与导航（已完成） | 修组合入口落点/active 态；统一页面命名；建立最小字号；合并重复动作 | 每个侧栏项落到唯一 surface；active 与 URL 一致；390 无页面横向滚动；键盘焦点可见 |
| 02 | 工坊·蓝图页（已完成，插入批次） | 首屏可编辑：项目元数据进右栏；摘要加只读标识；六步 stepper 去按钮化 | 1440/1024 首屏能看到输入框；编辑按钮聚焦项目简述；390 编辑卡前置；无横向溢出 |
| 03 | 启动台·当前 Bot（已完成） | 摘要 6→4 格；空对话补可点开场句；身份/状态/动作/对话前置 | 1440/1024 首屏能看到摘要、主动作和对话；开场句点击填入并聚焦；390 单列可读 |
| 04 | 工坊项目框架（已完成） | 13 个 surface 按容器宽度分级；≤620px 项目头上下两段；≤760px 工作窗口单列 | 1024 单行 13 个不折行；390 有“更多工作面”且无横向滚动；所有 surface 可达 |
| 05 | Bot 工作台 + 工作窗口（已完成） | 两套“首页”去重；工作窗口从长滚动改为分区/锚点 | 首屏能看到健康异常和下一步；滚动深度减少；无重复项目卡 |
| 06 | 启动台管理页（06-A 巡检页、06-B 运行日志页、06-C 平台接入页、06-D 能力中心、06-E 角色库已完成） | 巡检/日志/平台/能力/角色/设置/作业/文档逐页收紧 | 每页有明确空态/错误态/下一步；表单错误可定位 |
| 07 | 工坊专业面 A | Bot 本体/能力/渠道/会话覆盖/玩家数据 | 宿主 vs Bot vs 渠道边界清楚；能力两层页签命名一致 |
| 08 | 工坊专业面 B | 角色扮演/工程/编排 | 角色扮演长表单和窄屏可用；“编排”命名与真实能力一致 |
| 09 | 工坊交付面 | 评测/发布/观测 | 高风险动作有应用内确认；结果/历史/操作分区清楚 |
| 10 | 代码工作区 | 编辑器空态/文件树/搜索/问题/调试/设备/回放/试跑 | 侧栏与底部工具顺序一致；空态有最近文件/快捷入口；底部面板不挤编辑器 |
| 11 | 覆盖层与兜底 | Agent/命令面板/项目对话框/空态/移动端/无障碍 | 焦点陷阱、Esc、窄屏、200% 缩放、reduced-motion 全部走查 |

> 02 是根据“蓝图页啥也不能点”的实际反馈插入的批次；原 02 启动台顺延为 03。stepper 原计划并进“工坊项目框架”，本次先完成“去按钮化”，13 个 surface 的溢出仍留在 04。

## 8. 盘点结论

- **基础能力**：路由、真实 IPC、加载/空/错误态、会话恢复、快捷键、主题、响应式抽屉都已经有实现；当前更像“功能齐全但信息架构和视觉节奏需要收紧”，不是从零补功能。
- **最该先修的不是视觉细节，而是导航语义**：侧栏两个组合入口不落目标面，是用户能直接感知的错误；01 已修复，后续页面的打磨可以建立在正确入口上。
- **不建议一次性重做全部 CSS**：现有令牌和组件边界已经存在，逐面收紧更安全，也能每批跑 `pnpm test` / `build` / `check:budget`。

## 9. 验证口径（每批都执行）

- 真实页面：1440×900、1024×768、390×844 三档；浅色/深色各一次。
- 交互：键盘 Tab/Enter/Esc、焦点返回、未保存离开、前进/后退、窄屏抽屉互斥。
- 工程：`pnpm --dir apps/web run typecheck`、`test`、`lint`、`lint:css`、`build`、`check:budget`。
- 视觉：改动前后同路由截图对比；有首屏预算变化时记录 JS/CSS 字节数。

## 10. 01 完成记录（2026-12-03）

### 改动

- 侧栏把两组模糊入口拆成 6 个直达工作面：
  - 开发工作面：蓝图、能力、工程。
  - 交付工作面：评测、发布、观测。
- `BotDeckSidebar` 新增 `studioSurface` 入参，由 `BotDeckShell` 传入；当前工作面用 `aria-current="page"` 和 `is-active` 同时表达。
- 项目行只在 `view=project` 时 active；代码行只在 `view=code` 时 active，避免两行同时高亮。
- “会话覆盖”补 active 态；`Bot 工作台 / 模板库 / 角色库 / 代码编辑子工作区` 补 `aria-current`。
- 代码侧栏“文件”从无行为的 `<button>` 改为静态指示 `<div aria-current="page">`；工具顺序与底部面板统一为：问题、搜索、调试、试跑、设备、回放；工具补 `aria-pressed` 和 active 态。
- 代码态顶栏“保存”只在当前文件有未保存修改时可用。
- 壳层/侧栏/项目页元信息最小字号从 9–10px 提到 10–11px；工作面 tabs 从 10px 提到 11px。

### 验证

- `pnpm run typecheck`：通过。
- `pnpm run lint`：0 errors，保留 6 条既有 hook warning。
- `pnpm run lint:css`：通过。
- `pnpm test`：105 个文件 / 1097 个用例通过。
- `pnpm run build` + `check:budget`：通过。
  - 首屏 JS 392,221 B / 预算 400,000 B；gzip 124,496 B / 130,000 B。
  - 首屏 CSS 93,550 B / 94,000 B（余量 450 B；下一批需先回收 CSS 空间）。
- 真实 Chrome 1440 + 1024 + 390 验收：
  - 点“蓝图”→ URL `?view=project&studio=overview&surface=blueprint`，侧栏 `aria-current=page`。
  - 点“观测”→ URL `?view=project&studio=overview&surface=observe`，侧栏 `aria-current=page`。
  - 1024：root `1024/1024`、侧栏 `279/279`、工作面 tabs `694/694`（两行，高 66）、主区 `744/744`，无横向溢出。
  - 390 抽屉侧栏 `scrollWidth=279`、`clientWidth=279`，无横向溢出。
  - 代码侧栏顺序为“问题、搜索、调试、试跑、设备、回放”；点“问题”后 `aria-pressed=true`。
  - 页面运行无 console error。
- 截图：`audit/ui-01/1440-studio.png`、`1440-blueprint.png`、`1440-code.png`、`1024-studio.png`、`1024-observe.png`、`390-nav.png`。

## 11. 02 完成记录（2026-12-03）

### 改动

- `BlueprintSurface` 改为两栏：左栏保留摘要、能力声明、权限与预算、Bot 映射；右栏放 `StudioBriefEditor`。1440/1024 首屏直接看到项目简述、验收标准、版本输入框。
- 摘要右侧 chip 改为 `只读推导 · N 项能力`，把“推导事实”和“可编辑元数据”分开。
- 摘要动作新增 `编辑项目说明` 主按钮：点击滚动到右栏并聚焦第一个 textarea；`打开入口` 与 `编辑 hbot.json` 继续按文件是否存在禁用。
- `01–06` stepper 加 `bd-stepper--readonly`：去掉 pill 背景、边框和圆角，保留编号与完成态；当前步仍用品牌色，但不再有按钮式底色；`aria-label` 改为“工坊流程进度（只读）”。
- `.bd-hero__actions` 补 `flex-wrap: wrap`，第三个按钮在 1024/390 不会挤出容器。
- `BlueprintSurface` 在 `max-width: 980px` 下变单列，编辑卡 `order: -1`，390 先看到可编辑区。
- 测试补：只读 chip、项目元数据卡、编辑按钮聚焦项目简述、stepper 只读语义。

### 验证

- `pnpm run typecheck`、`lint`、`lint:css`、`test`、`build`、`check:budget` 全部通过。
- `pnpm test`：105 个文件 / 1097 个用例通过；`studio-surfaces.test.tsx` 14 个通过。
- `pnpm run lint`：0 errors，保留 6 条既有 hook warning。
- 首屏预算：
  - JS 392,221 B / 400,000 B；gzip 124,504 B / 130,000 B。
  - CSS 93,893 B / 94,000 B，只剩 107 B 余量。
- 真实 Chrome：
  - 1440×900：root `1440/1440`；摘要卡 `442×268 @ (304,340)`；编辑栏 `280×681 @ (756,340)`；首个 textarea 顶部 `460 < 900`。
  - 1024×768：root `1024/1024`；编辑栏宽 `280`；首个 textarea 顶部 `460 < 768`。
  - 390×844：root `390/390`；编辑栏宽 `362`；首个 textarea 顶部 `461 < 844`。
  - stepper 首项 `borderTopWidth=0px`、`backgroundColor=transparent`。
  - 点“编辑项目说明”后 `activeElement=TEXTAREA`，label 为“项目简述（≤2000）”。
  - 输入并保存后，`brief` 值保留，提示“已保存到 `.hbot/studio.json`。”
  - 页面 console error 为空。
- 截图：`audit/ui-02/1440-blueprint.png`、`1440-blueprint-full.png`、`1024-blueprint.png`、`390-blueprint.png`。

### 未处理

- 13 个 surface tabs 在 1024 仍为两行、390 仍横向滚动，留在 04“工坊项目框架”。
- 只读能力/权限卡尚未折叠；本次用两栏解决首屏可编辑，折叠留到后续。
- CSS 仅余 107 B，下一批必须先回收样式空间，不能直接抬预算。

## 12. 03 完成记录（2026-12-03）

### 改动

- `BotRunHome` 摘要从 6 格压成 4 格：平台适配器、模型、运行位置、运行状态；运行状态合并运行时长、队列、失败计数，停止时明确显示“未运行”，不再出现“已运行 —”。
- 摘要字号从 8/11/8 提到 10/12/10；桌面 4 列，内容容器 ≤680px 时 2 列。
- `BotChatPanel` 空态补 3 个可点开场句：“介绍一下你自己”“你现在能做什么？”“用一句话说明设定”。点击只填入并聚焦输入框，不自动发送。
- 修复旧空态被通用 `min-height:70vh` 裁切的问题：`bd-chat-empty` 取消 70vh，聊天空态改 flex 居中；标题、说明、开场句现在完整可见。
- 测试补：4 格摘要、停止态“未运行”、空态点击填入并聚焦。

### 验证

- `pnpm run typecheck`、`lint`、`lint:css`、`test`、`build`、`check:budget` 全部通过。
- `pnpm test`：105 个文件 / 1098 个用例通过；`bot-home.test.tsx` 14 个、`bot-chat-panel.test.tsx` 10 个通过。
- `pnpm run lint`：0 errors，保留 6 条既有 hook warning。
- 真实 Chrome 1920/1440/1024/390：
  - 桌面摘要高度 `109 → 68px`（-41px），390 从 `170 → 135px`（-35px）。
  - 对话区顶部桌面 `327 → 286px`（-41px），390 `447 → 412px`（-35px）。
  - 四个摘要项固定为“平台适配器 / 模型 / 运行位置 / 运行状态”；三句开场句均已渲染。
  - 1440 点击第一句后 `activeElement=TEXTAREA`，值为“介绍一下你自己”。
  - 四档 `documentElement.scrollWidth === clientWidth`，无横向溢出；console error 为空。
  - 深色主题 1440/390 各验一次：摘要、开场句、输入框对比正常，console error 为空。
- 首屏预算：
  - JS 392,252 B / 400,000 B；gzip 124,536 B / 130,000 B。
  - CSS 93,893 B / 94,000 B，余量 107 B。
- 截图：`audit/ui-03/1920-after.png`、`1440-after.png`、`1440-starter.png`、`1024-after.png`、`390-after.png`、`1440-dark.png`、`390-dark.png`；改动前对照为同目录 `*-before.png`。

### 未处理

- 1440 且 Agent 栏展开时，侧栏“这个 Bot 的下一步”从 797px 开始，首屏只看到标题，5 个入口仍在折叠线下；当前由顶部“开发/配置”和空态开场句承担第一动作。
- 390 首屏能看到前两句开场句，第三句需要下滑；空态已完整渲染，不再是裁切。
- “运行设置”卡仍重复摘要里的模型/端点/密钥，侧栏总高 660px（1920 为 919px）；留给 05“Bot 工作台 + 工作窗口”处理。

## 13. 04 完成记录（2026-12-03）

### 改动

- `SURFACES` 保持 13 个面的顺序，新增三档可见级别：
  - `always`：Bot 本体、蓝图、角色扮演、工作窗口。
  - `wide`：能力、渠道、会话覆盖、玩家数据。
  - `more`：编排、评测、发布、观测、工程。
- 工作面 tabs 改为容器查询，而不是视口断点：
  - 内容容器 >1040px：13 个面全平铺，保留图标。
  - ≤1040px：隐藏图标、收紧内边距，13 个面单行放下。
  - ≤680px：保留 8 个面 + 右侧“更多工作面”下拉；下拉包含 9 个非核心面。
  - ≤560px：只保留 4 个核心面 + “更多工作面”；当前面在溢出区时，下拉直接显示该面名称并用品牌色描边。
  - 三个语义组之间只加 5px 呼吸间距，不加分组标题，避免再占一行。
- 项目头在内容容器 ≤620px 时改为上下两段：项目信息在上，启动/切换/代码编辑三个动作在下且保持一行；1024/1440 仍保持左信息右动作。
- 工作窗口在内容容器 ≤760px 时改为单列，修掉 390/600/768 下“项目状态”被挤成 80px 竖排字的问题；10 张卡的长滚动仍留给 05。05 又把单列阈值收窄到 ≤620px，让 1440/1024 的 732/696 容器恢复两列。
- 把项目框架样式从首屏 `hub-pages.css` 拆到 `styles/studio-project.css`，由懒加载的 `studio-pages.tsx` 引入；没有抬 CSS 预算，反而回收了 02 只剩 107 B 的空间。
- 测试补：13 个工作面按钮、窄屏下拉可切到“发布”。

### 验证

- `pnpm run typecheck`、`lint`、`lint:css`、`test`、`build`、`check:budget` 全部通过。
- `pnpm exec vitest run`：105 个文件 / 1099 个用例通过；`studio-surfaces.test.tsx` 15 个通过。
- `pnpm run lint`：0 errors，保留 6 条既有 hook warning。
- 真实 Chrome 七档：
  - 1920：nav `1212×37`，13 个面 + 图标，1 行。
  - 1440：nav `732×35`，13 个面，1 行（改动前 `732×68`、2 行）。
  - 1280（Agent 栏展开）：nav `572×38`，8 个面 + “更多工作面”，1 行。
  - 1024：nav `696×35`，13 个面，1 行（改动前 `696×68`、2 行）；点“工程”后 URL `surface=engineering`，active 为“工程 8”。
  - 768：nav `460×38`，4 个面 + “更多工作面”，1 行。
  - 600：nav `572×38`，8 个面 + “更多工作面”，1 行。
  - 390：nav `362×38`，4 个面 + “更多工作面”，1 行；改动前 nav `scrollWidth 943 / clientWidth 360`，只能横向滚动。
  - 390 选择“发布”后 URL `surface=release`，下拉显示“发布”，发布面真实渲染。
  - 七档 `documentElement.scrollWidth === clientWidth`，console error 为空。
  - 深色 1440/390：13 个面 / 4 个面 + 下拉，对比正常，console error 为空。
- 首屏预算：
  - JS 392,252 B / 400,000 B；gzip 124,538 B / 130,000 B。
  - CSS 90,655 B / 94,000 B，余量 3,345 B（02 记录里的 107 B 已由本次拆分回收）。
- 截图：`audit/ui-04/1920-after.png`、`1440-after.png`、`1280-after.png`、`1024-after.png`、`1024-engineering.png`、`768-after.png`、`600-after.png`、`390-after.png`、`390-more-release.png`、`1440-dark.png`、`390-dark.png`；1440/1024/390 改动前对照为同目录 `*-before.png`。

### 未处理

- ≤680px 时“更多工作面”里同时包含 8 个面中已可见的 4 个 `wide` 面；这是为了在 390 也能用同一个下拉访问全部 9 个非核心面。后续若要做分组菜单，可在下拉内按“开发/交付”分组。
- 1280 且 Agent 栏展开时只显示 8 个面，其余 5 个在“更多工作面”；这是容器宽度 572px 的真实上限，不是断点写死。
- 工作窗口仍是 10 张卡纵向堆叠；本次只修窄屏单列，分区/锚点已在 05 处理。

## 14. 05 完成记录（2026-12-03）

### 结论

- “Bot 工作台”和“工作窗口”的职责分开：工作台只负责选面、看当前 Bot 和项目摘要；工作窗口负责运行交接、异常处理和交付。
- 删掉了 `StudioHome` 的第三套 overview 分支：它实际不可达，但仍保留着一整套 hero/KPI/项目卡/工具卡；现在 `StudioHome` 只负责模板库和角色库。
- 工作窗口首屏从“项目状态 + 健康列表”改成“下一步 + 三区锚点”：先看异常和动作，再看运行，最后交付/工程。
- 1440 下页面内容高度从旧 10 卡结构的最后一张卡底约 2,548px 收到 1,970px，约 -23%；1024 同为 1,970px；390 首屏可见异常标题、解释和两个动作。

### 改动

- `apps/web/src/features/studio/studio-pages.tsx`
  - `WorkbenchSurface` 新增 `onSurface`；首屏 hero 从健康最差项推导，给出标题、解释、主 CTA 和次 CTA。
  - 删除“项目状态”卡；项目根/清单/入口不再重复，hero 摘要只保留 Bot、清单、文件。
  - 10 张卡拆成 `运行 / 交付 / 工程` 三区，每区有稳定 `id`；顶部“跳到 运行 4 / 交付 4 / 工程 1”用 `scrollIntoView` 跳转。
  - 健康卡放在运行区第一张；Bot 登记、Agent 运行账本、人工工单保留。
  - 下一步动作按病因分流：渠道没核对 -> 渠道；清单/能力 -> 能力；bots.json -> 直接打开文件；入口/钩子 -> 打开入口代码；全通过且运行中 -> 观测；全通过且停止 -> 启动 Bot。
  - `StudioHome` 只保留 `templates / roles`，overview 返回 `null`；`botdeck-shell.tsx` 不再向它传项目/代码回调。

- `apps/web/src/features/bot/bot-dev-home.tsx`
  - “内容”组工作面数从 5 改为 4（实际就是 4 张卡）。
  - 侧栏“项目状态”改为“项目摘要”：只留清单、文件、最近更新；原来的 4 条健康项换成一条“下一步：…”+“去工作窗口”，完整健康检查只在工作窗口出现。

- `apps/web/src/styles/studio-project.css`
  - 新增 `.bd-workbench--zones`、hero、分区导航、zone head、三套 grid。
  - 04 的 ≤760px 单列阈值收窄到 ≤620px：1440/1024 的 732/696 内容容器恢复两列，768 的 460 容器仍单列。
  - ≤620px 时 hero/分区头改单列，按钮左对齐。

- `apps/web/src/styles/bot-home.css`：新增 `.bd-dev-side-health` 的侧栏下一步卡样式，替换旧 4 条 `.bd-dev-health` 列表。

- `apps/web/src/lib/use-bot-health.ts`、`apps/web/src/lib/bot-health.ts`
  - 入口读盘增加“读取中”态：`entryLoading` 为 true 时不生成 `hooks` 项，避免首屏把“还没读完”误报成“入口还没读到”的假警告。
  - 入口源码按 `projectRoot + entryPath` 做 key；换项目/换入口时先清空旧源码，读到成功或失败后才落定 `entryReady`。
  - `WorkbenchSurface` 首屏因此不会先闪一条错误入口告警；等读盘完成后再按真实结果给出渠道/入口/钩子的下一步。

- `apps/web/src/features/studio/studio-surfaces.test.tsx`：新增“首屏给出健康异常与下一步、三分区、无项目状态卡、去渠道”测试；首屏标题改为 `waitFor`，避免入口读盘快慢导致测试抖动。

### 验证

- 真实 Chrome（浅色）：
  - 1920：页面可视 990，滚动高 1907；运行区 781、交付区 456、工程区 189；健康卡 691×380，Bot 登记 511×285。
  - 1440：页面可视 810，滚动高 1970；健康卡 415×394，Bot 登记 307×301；交付卡 361×162/145；工程摘要 732×141。
  - 1024：页面可视 678，滚动高 1970；健康/Bot 两列 394/292，交付 343/343。
  - 768：页面可视 810，滚动高 2838，单列；600：滚动高 2727；390：滚动高 2966，单列。
  - 六档 `documentElement.scrollWidth === clientWidth`，无横向溢出；console error 为空。
- 交互：
  - 1440 点“交付”：`scrollTop 0 -> 1160`，`bd-workbench-delivery` top 141。
  - 点“工程”：滚到页面最大值 1160，`bd-workbench-engineering` top 659。
  - 首屏“去渠道”：URL 变为 `surface=channels`，渠道面真实渲染。
- 深色 1440/390：hero 状态条、chip、按钮、分区头和健康项对比正常，console error 为空。

### 工程闸门

- `pnpm run typecheck`、`lint`、`lint:css`、`build`、`check:budget` 全部通过。
- `pnpm exec vitest run`：105 个文件 / 1,101 个用例通过；`studio-surfaces.test.tsx` 16 个通过，`bot-health.test.ts` 33 个通过。
- `pnpm run lint`：0 errors，保留 6 条既有 hook warning（`bot-live-trial.tsx` 2、`editor-surface.tsx` 3、`studio-pages.tsx` 1）。
- 首屏预算：
  - JS 392,463 B / 400,000 B；gzip 124,641 B / 130,000 B。
  - CSS 90,655 B / 94,000 B，余量 3,345 B。
- 懒加载 `studio-pages` CSS 32.92 kB / gzip 5.66 kB，新增样式没有进入首屏 CSS。

### 截图

- `audit/ui-05/workbench-1920-after.png`
- `audit/ui-05/workbench-1440-before.png`、`workbench-1440-after.png`
- `audit/ui-05/workbench-1024-before.png`、`workbench-1024-after.png`
- `audit/ui-05/workbench-768-after.png`、`workbench-600-after.png`
- `audit/ui-05/workbench-390-before.png`、`workbench-390-after.png`
- `audit/ui-05/workbench-1440-dark.png`、`workbench-390-dark.png`
- `audit/ui-05/studio-1920-after.png`、`studio-1440-before.png`、`studio-1440-after.png`、`studio-1024-before.png`、`studio-1024-after.png`、`studio-768-after.png`、`studio-600-after.png`、`studio-390-before.png`、`studio-390-after.png`

### 未处理

- 390 单列后总滚动 2,966px，比旧 10 卡结构略长；首屏已经能看到异常和下一步，但交付区四张卡仍可考虑折叠/分段。
- 03 遗留的“运行设置”重复摘要模型/端点/密钥、侧栏总高 660px（1920 为 919px）仍在，属于 06/07 的设置面。
- 04 的“更多工作面”下拉在 ≤680px 仍包含 4 个已可见的 `wide` 面，属于 04 的下拉分组优化，不在 05 范围。

## 15. 06-A 完成记录：启动台·巡检页（2026-12-03）

### 结论

- 巡检页首屏从“KPI + 阈值表单”改为“KPI + 巡检结论 + Bot 表”：先回答“哪台有事、下一步点哪”，再给明细和低频设置。
- `生成于` 从 KPI 移到结论卡的“更新于”；KPI 第四格改为“未处置”，直接把告警数量放在首屏。
- 9 列表格压到 7 列（Bot / 状态 / 运行 / 最近日志 / 最近活动 / 告警 / 操作），“运行时长 / 队列 / 连续失败”合成“运行”一格；390 的卡片行从 9 行降到 7 行。
- 设置卡改为默认折叠的“阈值与自动恢复”，摘要直接显示错误阈值、警告阈值和自动恢复开关；自动恢复记录与统计口径继续下移，口径说明默认收起。
- 表格“重启”改为“启动”：这个按钮实际派发 `bot_start`，只在非 running 时显示；starting/stopping 显示“切换中”，不提供会冲突的假按钮。

### 改动

- `apps/web/src/features/hub/hub-inspection.tsx`
  - 增加结论卡推导：有风险 Bot -> “先看：<Bot>”，列出降级/连续失败/窗口 error/未处置/无活动；无风险但停止 -> “没有告警，但有 N 台未运行”；无 Bot -> “还没有可巡检的 Bot”；全部运行 -> “没有需要处理的告警”。
  - 风险结论主动作“定位这台”滚动到对应行（行加 `id="inspection-bot-<botId>"`），次动作“看原始日志”；停止态主动作“去启动页”。
  - KPI 改为运行中 / 降级 / 异常 / 未处置；`generatedAt` 放进结论卡。
  - 巡检表移到设置卡之前；行风险条件扩展到 degraded、连续失败、error、未处置告警、stale。
  - 设置卡改成带 `aria-expanded` 的摘要按钮 + 条件渲染表单；保存消息加 `role="status"` / `role="alert"`，不改后端契约。
  - 统计口径改为 `<details>`，默认收起；保留原始日志入口。
- `apps/web/src/styles/hub-inspection.css`
  - 新增结论卡、折叠设置、口径说明和 ≤820px 响应式样式；约 2.3 kB，只在巡检页 lazy 加载时进入，不占启动台首屏 CSS。
- `apps/web/src/styles/hub-pages.css`
  - 移除 06 新增的巡检样式（迁到上面的 lazy 文件）；巡检表/告警格既有样式不动。
- `apps/web/src/features/hub/hub-inspection.test.tsx`
  - 断言风险结论标题、“定位这台”、操作列“启动”。
  - 设置保存测试先展开摘要，再点“自动恢复”并保存，保留旧 hash 断言。
- `apps/web/src/features/hub/hub-pages.test.tsx`
  - 旧快照测试的按钮名从“重启”改为“启动”，并断言新的停止态结论标题。

### 验证

真实 Chrome（浅色，`http://127.0.0.1:1420/?view=hub&hub=inspection`）：

| 宽度 | 页面滚动/可视 | 结论卡 top/h | 表格 top | 设置卡 top/h | 横向溢出 |
|---|---:|---:|---:|---:|---|
| 1920 | 810 / 810 | 271 / 135 | 420 | 520 / 59 | 无 |
| 1440 | 810 / 810 | 271 / 135 | 420 | 520 / 59 | 无 |
| 1024 | 810 / 810 | 271 / 135 | 420 | 520 / 59 | 无 |
| 390 | 897 / 754 | 285 / 149 | 448 | 692 / 73 | 无 |

- 改动前 1440 页面滚动高 939、表格 top 746；390 滚动高 1,436、表格 top 951，首屏看不到表格。改动后 1440 首屏完整看到结论卡和表格行，390 首屏看到结论卡并从 448px 开始看到表格。
- 390 的表格 `scrollWidth = clientWidth = 344`；四档 `documentElement.scrollWidth === clientWidth`。
- 设置摘要点击后 `aria-expanded=true`，表单体高 359px，错误阈值输入读到 `1`；再点收起。
- 结论卡“看原始日志”真实跳到 `?view=hub&hub=logs`；四档 console error 为空。
- 深色 1440/390：结论卡状态条、chip、按钮、表格和折叠摘要对比正常。

### 工程闸门

- `pnpm run typecheck`、`lint`、`lint:css`、`build`、`check:budget` 全部通过。
- `pnpm exec vitest run`：105 个文件 / 1,101 个用例通过；`hub-inspection.test.tsx` 2 个、`hub-pages.test.tsx` 6 个。
- 首屏预算：JS `392,498 B / 400,000 B`，gzip `124,653 B / 130,000 B`；CSS `90,655 B / 94,000 B`（06 样式拆到 lazy `hub-inspection` CSS 后，首屏 CSS 回到 05 的水平）。
- 新 `hub-inspection` CSS 构建产物 2,258 B，只随巡检页加载。

### 截图

- `audit/ui-06/inspection-1920-before.png`、`inspection-1920-after.png`
- `audit/ui-06/inspection-1440-before.png`、`inspection-1440-after.png`、`inspection-1440-settings.png`、`inspection-1440-logs.png`
- `audit/ui-06/inspection-1024-before.png`、`inspection-1024-after.png`
- `audit/ui-06/inspection-390-before.png`、`inspection-390-after.png`
- `audit/ui-06/inspection-1440-dark.png`、`inspection-390-dark.png`

### 未处理

- 当前 demo 数据只有 1 台 stopped Bot，没有 degraded/error/未处置告警，所以真实截图只覆盖“没有告警，但有 1 台未运行”分支；“先看：<Bot> / 定位这台”由 `hub-inspection.test.tsx` 的 mock 快照覆盖，尚未在真实页面播种异常 Bot 做视觉复核。
- 自动恢复记录为空时仍保留一张卡（约 80px），390 首屏下方会看到它的上半段；后续可考虑并入口径折叠区或空态一行。
- 06-B 仍是启动台其余管理页：运行日志、平台接入、能力中心、角色库、宿主设置、作业看板、设计文档。

## 16. 06-B 完成记录：启动台·运行日志页（2026-12-03）

### 结论

- 运行日志页改成真正的“剩余高度控制台”：页头固定，日志卡填满视口剩余高度；空态在卡内垂直居中，不再在 1440 只占 322px、下方留一大块白。
- 390/768/820 的页头改成上下两段：标题占满一行，`日志范围` 独占一行，三个动作下一行；390 标题从约 70px 竖排恢复为整行 29px，页头从 371px 降到 153px，日志卡从 top 469/底部 791 变为 top 245/高度 553，整页 754/754 不再裁切。
- 空态的主按钮从“只有选中具体 Bot 才能启动”扩展到“看全部 Bot 时也能启动当前停止的 Bot”；启动后文案切到“当前 Bot 已运行，但还没有输出”，不再在已运行时继续让用户“启动 Bot”。
- 有日志时发现一个真实缺陷：筛选工具栏样式原本寄居在 `replay.css`，启动台日志页没有加载那支 CSS，导致输入框、级别开关和计数全部挤成一行并被裁掉。工具栏样式迁到 `run-log.css` 后，390 的消息列从 110px 恢复到 174px，筛选条不再溢出。

### 改动

- `apps/web/src/features/hub/hub-logs-page.tsx`
  - 页面根加 `bd-page--logs`，引入 lazy `hub-logs.css`。
  - `canStartScoped` 改为 `startTarget`：单台范围只允许启动当前 Bot；全部范围且当前 Bot 停止时也显示启动 CTA；启动按钮加 `title`。
  - 空态说明加 `role="status"`，并把“全部 Bot 且当前 Bot 已运行”从“启动 Bot”改成“等待输出”；单台范围用该 Bot 自己的状态判断，不再借用当前 Bot 的 running。
- `apps/web/src/styles/hub-logs.css`（新增）
  - `.bd-page--logs` flex column + `overflow:hidden`；页头不收缩，`.bd-card--logs` 填满剩余高度，`.bd-empty--logs` 在卡内居中。
  - ≤820px 页头纵排、动作换行、日志范围占满一行；空态内边距收紧。
- `apps/web/src/features/run/run-log.tsx`
  - 引入新的 `run-log.css`，让工具栏样式跟随日志渲染器加载，不再依赖 replay 页是否打开。
- `apps/web/src/styles/run-log.css`（新增）
  - 承接原 `replay.css` 的 `.logs-toolbar*` 样式。
  - ≤820px 搜索框独占一行、级别按钮不收缩；日志行网格从 `62/52/96` 压到 `52/44/56`，把宽度让给消息列。
- `apps/web/src/styles/replay.css`
  - 移除已迁出的 `.logs-toolbar*` 块，不保留第二份样式。
- `apps/web/src/features/hub/hub-pages.test.tsx`
  - “全部 Bot”空态在停止时断言“启动 客服”；新增“全部 Bot 且当前 Bot 已运行”时改为等待输出、且不再出现启动按钮的用例。

### 验证

真实 Chrome（浅色，`http://127.0.0.1:1420/?view=hub&hub=logs`）：

| 宽度 | 改前页头 / 日志卡 top / 卡高 | 改后页头 / 日志卡 top / 卡高 | 改后空态高 | 横向溢出 |
|---|---:|---:|---:|---|
| 1920 | 80 / 184 / 322 | 80 / 184 / 664 | 662 | 无 |
| 1440 | 80 / 184 / 322 | 80 / 184 / 664 | 662 | 无 |
| 1024 | 80 / 184 / 322 | 80 / 184 / 664 | 662 | 无 |
| 390 | 371 / 469 / 322（卡底 791，视口 754） | 153 / 245 / 553 | 551 | 无 |

- 1920/1440/1024/390 的 `documentElement.scrollWidth === clientWidth`；390 的日志卡完整落在视口内，页面 754/754。
- 820/768 断点复核：页头 153px，标题宽度 512/460px 均为整行；日志卡 top 245、高 609，不再出现竖排标题。
- 有日志状态（注入 80 行做布局复核）：1440 工具栏 33px、滚动区 629px、消息列 480px；390 工具栏 64px、滚动区 487px、消息列 174px；四档无横向溢出，控制台无 error。
- 交互：点“错误”级别后计数 `10 / 40 行`，行 class 全为 `log--error`；清筛后输入“第 12 条”得到 `1 / 40 行`；“清空视图”回到空态并重新出现“启动 演示 bot”；“下载当前日志”真实产生 `hbot-logs-2026-12-03-...log`，`download.failure()` 为 null。
- 启动反馈：空态点“启动 演示 bot”后状态从 stopped → running，CTA 收起，文案变为“当前 Bot 已运行，但还没有输出。触发一条消息，或稍后刷新。”；状态栏同步显示运行中。
- 深色 1440/390：空态、范围选择、按钮、日志级别色和筛选计数对比正常；深色有日志状态也复核了 390。

### 工程闸门

- `pnpm run typecheck`、`lint`（0 errors，6 条既有 hook warning）、`lint:css`、`build`、`check:budget` 全部通过。
- `pnpm exec vitest run`：105 个文件 / 1,102 个用例通过；`hub-pages.test.tsx` 7 个、`run-log.test.tsx` 13 个。
- 首屏预算：JS `392,591 B / 400,000 B`；gzip `124,687 B / 130,000 B`；CSS `90,655 B / 94,000 B`。
- 构建产物：`hub-logs-page` CSS `0.59 kB`、`run-log` CSS `1.69 kB`，均不进入首屏 CSS；`hub-logs-page` JS `4.40 kB`。

### 截图

- `audit/ui-07/logs-1920-before.png`、`logs-1920-after.png`
- `audit/ui-07/logs-1440-before.png`、`logs-1440-after.png`、`logs-1440-populated.png`、`logs-1440-started.png`
- `audit/ui-07/logs-1024-before.png`、`logs-1024-after.png`
- `audit/ui-07/logs-820-after.png`、`logs-768-after.png`
- `audit/ui-07/logs-390-before.png`、`logs-390-after.png`、`logs-390-populated.png`、`logs-390-started.png`
- `audit/ui-07/logs-1440-dark.png`、`logs-390-dark.png`、`logs-390-dark-populated.png`

### 未处理

- 当前 demo 只有 1 台 Bot，启动后 mock 状态会到 running，但不会有真实 stdout；有日志状态的截图和筛选验证是用 `runStore` 注入 80 行做的布局/交互复核，真实运行时日志仍需在实际项目运行后另做一次端到端验证。
- 单行日志固定行高、超长消息用省略号截断、`title` 保留全文，这是 `RunLog` 的既定窗口化取舍；本批只把窄屏消息列从 110px 放宽到 174px，没有改成多行换行。
- 06-E 已在第 21/22 节收口：作业看板、设计文档。

## 17. 06-C 完成记录：启动台·平台接入页（2026-12-03）

### 结论

- 修掉一个真实状态矛盾：平台卡头和 Bot 行原先用 `runtimes[botId]` 判断“订阅中”，而 `runtimes` 会保留停止后的旧读模型。真实 demo 状态栏写“已停止”，卡头却写“1 个订阅中”、Bot 行写“订阅中 · — · 队列 —”。现在运行态只认 `bot.status`，停止就是“已停止”，只在该 Bot 真正 running/degraded 时才展示运行时长和队列。
- 连接状态从一行小字改成显式徽章：`已连接`、`未连接`、`不适用`、`状态未知`、`读取中` 五态；适配器还没读到时先显示读取中，失败后显示状态未知，不再让用户猜颜色点。
- Bot 读数改成带标签的指标网格：运行、连接数、最近活动、连接耗时、心跳 RTT；端点、端口与适配器说明单独成行。390 下运行独占一行、其余两列，阅读顺序不再 Z 字。
- 页头从长技术说明改成“一句用户口径 + 页面级状态行”：`1 个平台 · 1 个 Bot · 0 个运行中 · 0 个已连接 · 1 个待处理`；每个平台卡只在有异常时显示 `N 个待处理`。`health()` 口径与“连接耗时不是实时 RTT”收进页底 `<details>读数口径</details>`，不再每卡重复。
- 页面不再是只能刷新：右上加“去渠道配置”，空态加“去工坊创建 Bot”，错误卡加重试；`HubPageView` 把 `onOpenChannels/onOpenDev` 真正接到页面，点击“去渠道配置”会落到 `?view=project&studio=overview&surface=channels`。
- CSS 继续按页拆分：平台卡片、Bot 行和本页新样式全部移入 lazy `hub-platforms.css`，`hub-pages.css` 不再为启动台首屏静态携带平台块。首屏 CSS 从 `90,655 B` 降到 `89,278 B`。

### 改动

- `apps/web/src/features/hub/hub-platforms-page.tsx`
  - 新增 `isLiveStatus()`，运行态只用 `bot.status`；`liveRuntime` 仅在 running/degraded 时读取。
  - 页头新增页面级 `summary`（`role="status"`、`aria-live="polite"`），平台卡新增待处理徽章。
  - 新增 `connectionBadge()`：读取中 / 状态未知 / 不适用 / 已连接 / 未连接。
  - Bot 行改为 `dl` 指标网格，新增端点、端口、适配器说明；端口从脱敏端点解析，取不到写 `—`。
  - 新增 `onOpenChannels`、`onOpenDev` props；页头“去渠道配置”、空态“去工坊创建 Bot”、错误卡“重试”都有真实动作。
  - 错误从只摊原始错误改为 `role="alert"` + 重试；刷新中禁用刷新按钮并显示“刷新中…”。
  - 每卡重复的 `health()` 说明上移为页级 `<details>`，保留“没有这个读数写不适用”和凭据不进 UI 的边界。
- `apps/web/src/styles/hub-platforms.css`（新增，构建产物 4.07 kB）
  - 承接原 `hub-pages.css` 的平台网格/卡头/图标/列表/Bot 行基础样式，并加上本页状态徽章、指标网格、页脚口径和 820/720 断点。
  - 720 以下平台网格单列；指标网格两列，运行占整行；错误卡允许换行。
- `apps/web/src/styles/hub-pages.css`
  - 移除平台块（原 686–778 行附近及 720 断点），样式由 lazy `hub-platforms.css` 接管；日志空态块保留。
- `apps/web/src/features/hub/hub-page-view.tsx`
  - `HubPlatforms` 调用改为传 `onOpenChannels` / `onOpenDev`；其余未改。
- `apps/web/src/features/hub/hub-pages.test.tsx`
  - 平台用例从 1 个扩到 4 个：旧 runtime 不冒充订阅中、渠道入口可点、无 Bot 创建入口、适配器读取失败后重试并重新读取。
  - 平台断言改为检查标签 + 值、“状态未知”和单条页面级读数口径。

### 验证

真实 Chrome（浅色，`http://127.0.0.1:1420/?view=hub&hub=platforms`，demo：1 个平台 / 1 台 stopped Bot）：

| 宽度 | 改前页头 / 卡 top / 卡尺寸 | 改后页头 / 卡 top / 卡尺寸 | 横向溢出 |
|---|---:|---:|---|
| 1920 | 101 / 205 / 1212×181 | 105 / 209 / 1212×267 | 无 |
| 1440 | 120 / 224 / 732×201 | 125 / 229 / 732×267 | 无 |
| 1024 | 120 / 224 / 696×201 | 125 / 229 / 696×267 | 无 |
| 390 | 180 / 278 / 362×276 | 165 / 263 / 362×305 | 无 |

- 1920/1440/1024/390 页面高度均为 810/810 或 754/754，`documentElement.scrollWidth === clientWidth`；390 平台卡底部 568，页脚口径与状态栏都在首屏内。
- 820/768 断点：页头 165px，卡 top 263，平台卡 267px；标题、动作和状态行不竖排。
- 状态语义：改前卡头 `1 个订阅中`、Bot 行 `订阅中` 与状态栏“已停止”矛盾；改后 `0 个运行中`、Bot 行“已停止”、平台 `1 个待处理`、徽章“未连接”。
- 已连接分支：在运行日志页真实启动 demo Bot，再用侧栏回到平台页；页面变成 `1 个运行中 · 1 个已连接 · 0 个待处理`，徽章“已连接”，告警徽章消失，运行显示“运行中 · 0 秒 · 队列 0”。
- 渠道动作：点“去渠道配置”真实落到 `?view=project&studio=overview&surface=channels`，页面标题 `hbot-demo`，渠道工作面开始渲染。
- 错误重试：单元测试 mock `adapter_list` 拒绝后出现 `role="alert"` 和原始错误，点“重试”后重新 dispatch 并清除告警。
- 深色 1440/390：页头、状态行、未连接徽章、指标标签、端点行、页脚折叠和底部状态栏对比正常；控制台无 error。

### 工程闸门

- `pnpm run typecheck`、`lint`（0 errors，6 条既有 hook warning）、`lint:css`、`build`、`check:budget` 全部通过。
- `pnpm exec vitest run`：105 个文件 / 1,105 个用例通过；`hub-pages.test.tsx` 10 个。
- 首屏预算：JS `392,658 B / 400,000 B`；gzip `124,711 B / 130,000 B`；CSS `89,278 B / 94,000 B`（06-B 时 CSS 为 `90,655 B`）。
- 构建产物：`hub-platforms-page` CSS `4.07 kB`、JS `6.57 kB`，CSS 不进入首屏；`hub-pages` CSS `27.98 kB`。

### 截图

- `audit/ui-08/platforms-1920-before.png`、`platforms-1920-after.png`
- `audit/ui-08/platforms-1440-before.png`、`platforms-1440-after.png`、`platforms-1440-connected.png`、`platforms-1440-channels.png`
- `audit/ui-08/platforms-1024-before.png`、`platforms-1024-after.png`
- `audit/ui-08/platforms-820-after.png`、`platforms-768-after.png`
- `audit/ui-08/platforms-390-before.png`、`platforms-390-after.png`、`platforms-390-connected.png`
- `audit/ui-08/platforms-1440-dark.png`、`platforms-390-dark.png`

### 未处理

- 真实 demo 只有 1 个 local 适配器，截图覆盖了“未连接”和 mock 启动后的“已连接”，但没有真实多平台矩阵；`连接数/心跳/连接耗时` 的真实值分支仍需要在实际 QQ/微信/抖音适配器上做一次端到端视觉复核。
- 适配器读取失败的真实视觉只由单测覆盖；没有在真实页面制造 `adapter_list` 拒绝来截错误卡。
- 端点脱敏仍由后端 `health()` 负责；本页只保证显示值和“不适用”口径，不额外做前端截断。
- 06-E 已在第 21/22 节收口：作业看板、设计文档。

## 18. 06-D 完成记录：启动台·能力中心（2026-12-03）

### 结论

- 先修“看不到”的问题：能力页嵌在 `bd-card--embed` 里，1920/1440 固定 `max-height: 840px`、390 固定 `604px`，而声明页内容实际是 `1237 / 1254 / 1376px`；四个宽度的页面都没有滚动，用户只能靠卡片内部一个没有提示的滚动区看下半段。现在能力页取消这个固定高度，交给 `.bd-page` 正常滚动。
- 默认页先给结论：声明卡只展开已声明的 2 项；未声明 10 项收进 `<details>`，不再一上来铺满 12 行。声明项没有参数时只显示字段名，不再出现 `capabilities.state.kv：` 这种空冒号。
- 三张卡按“已知 -> 已授权 -> 未知”排列：声明（capabilities）→ 授权（permissions）→ 装配（运行时）；装配卡明确写“这里不显示已就绪”，避免把静态声明画成运行时可用。错误码与加载规则收进页底 `<details>`。
- 四张目录表在窄屏不再硬塞四列：≤820px 每个 `tr` 变成带 `data-label` 的小卡。平台表在 390 下不再出现“原生可用”逐字竖排；平台说明也收进 `<details>`，不再追加 10 段长文。
- 六个页签只保留一个刷新入口：刷新从目录表内部上移到工具栏，目录通过 `refreshToken` 重新读取。声明页签保留“重读清单 / 编辑声明与授权”两个动作，目录页签显示“只读目录 / 刷新目录”，Bot 默认显示“当前 Bot 共享 / 刷新默认”。
- 页头动作改成真实落点：`去工坊 · Bot 本体` 走新增的 `onOpenBot`，落到 `?view=project&studio=overview&surface=settings` 的 Bot 本体面，不再落到工作台 overview。

### 改动

- `apps/web/src/features/workbench/capabilities-view.tsx`
  - 新增 `CapabilityLine`，统一声明/未声明行的字段来源文案。
  - 默认页拆成已声明列表 + 未声明 `<details>`；声明卡加“已声明 X 项，未声明 Y 项”的摘要。
  - 工具栏增加 `catalogRefresh`，非声明页签统一从页头刷新。
  - 装配卡改为“未知”徽章 + 短说明；错误码脚注改为 `<details>`。
- `apps/web/src/features/workbench/capabilities-catalog.tsx`
  - 接收 `refreshToken`，随页头刷新重新读取当前 tab。
  - 四张表加 `wb-table--responsive` 和 `data-label`；平台/工具表加固定列宽类。
  - 平台说明包进 `<details className="wb-catalog__notes">`；移除目录内部的浮动“刷新”按钮。
- `apps/web/src/styles/capabilities.css`
  - `.bd-page--capabilities .bd-card--embed` 取消固定高度与内部滚动。
  - 新增能力折叠明细、卡头、脚注、平台说明的样式。
  - 新增 `@media (max-width: 820px)` 的表格转卡片规则；桌面补平台表 17/15/26/42、工具表 28/10/8/54 列宽。
- `apps/web/src/features/hub/hub-embedded-pages.tsx`、`hub-page-view.tsx`、`apps/web/src/app/botdeck-shell.tsx`
  - 能力页新增 `onOpenBot`，从壳层直接落到 Bot 本体面；保留 `onOpenDev` 作为无专属入口时的兜底。
- `apps/web/src/features/workbench/capabilities-view.test.tsx`（新增）
  - 覆盖已声明 2 项、未声明 10 项默认收起、点击展开、字段空参数不补冒号、重读清单重新请求。
- `apps/web/src/features/workbench/capabilities-catalog.test.tsx`
  - 新增 `refreshToken` 变化会重新读取当前目录的回归。
- `apps/web/src/features/hub/hub-pages.test.tsx`
  - 新增能力页优先调用 `onOpenBot`、不误用 `onOpenDev` 的入口测试。

### 验证

真实 Chrome（`http://127.0.0.1:1420/?view=hub&hub=capabilities`，demo：2 项已声明 / 10 项未声明 / 1 个 local 平台 / 2 个功能包 / 1 个插件 / 12 个 Agent 工具）：

| 宽度 | 改前页头 / 卡 top / 卡高 / 内容高 | 改后页头 / 卡 top / 卡高 / 内容高 | 结果 |
|---|---:|---:|---|
| 1920 | 80 / 184 / 840 / 1237 | 80 / 184 / 656 / 654 | 内容完整，无卡内裁切 |
| 1440 | 80 / 184 / 840 / 1254 | 80 / 184 / 673 / 671 | 内容完整，无卡内裁切 |
| 1024 | 100 / 204 / 840 / 1254 | 80 / 184 / 673 / 671 | 副标题收短后页头 100→80，内容完整，无横向溢出 |
| 390 | 120 / 218 / 604 / 1376 | 120 / 218 / 760 / 758 | 页面可滚 934 / 754，底部可到 |

- 820/768：四张目录表转为 482/430px 宽的分行卡片，`documentElement.scrollWidth === clientWidth`，没有横向溢出；平台第一行高度 162，字段名与值不再挤成竖排。
- 1440 平台表列宽改为 119/105/183/295；1920 为 201/177/307/496；平台名不再因为列太窄而折行。
- 真实交互：点“去工坊 · Bot 本体”落到 `?view=project&studio=overview&surface=settings`，页面出现“Bot 本体”与入口代码/人设/模型表单；点默认页“未声明 10 项”真实展开；点“刷新目录”由工具栏触发当前目录重读。
- 深色 1440/390：声明卡、折叠明细、授权未授权徽章、装配未知徽章、平台表格和底部状态栏对比正常；控制台无 error。

### 工程闸门

- `pnpm run typecheck`、`lint`（0 errors，6 条既有 hook warning）、`lint:css`、`build`、`check:budget` 全部通过。
- `pnpm exec vitest run`：106 个文件 / 1,109 个用例通过；`hub-pages.test.tsx` 11 个、`capabilities-catalog.test.tsx` 8 个、`capabilities-view.test.tsx` 2 个。
- 首屏预算：JS `392,751 B / 400,000 B`；gzip `124,754 B / 130,000 B`；CSS `89,278 B / 94,000 B`。
- 构建产物：`capabilities-view` CSS `6.40 kB`、JS `15.41 kB`；`capabilities-catalog` JS `18.22 kB`，均不进入首屏；`hub-pages` CSS `27.98 kB`。

### 截图

- `audit/ui-09/capabilities-1920-before.png`、`capabilities-1920-after.png`
- `audit/ui-09/capabilities-1440-before.png`、`capabilities-1440-after.png`、`capabilities-1440-missing-open.png`
- `audit/ui-09/capabilities-1024-before.png`、`capabilities-1024-after.png`
- `audit/ui-09/capabilities-820-after.png`、`capabilities-768-after.png`
- `audit/ui-09/capabilities-390-before.png`、`capabilities-390-after.png`、`capabilities-390-missing-open.png`、`capabilities-390-bottom-final.png`
- 1440 各页签：`capabilities-1440-项目功能包-after.png`、`capabilities-1440-Bot-默认-after.png`、`capabilities-1440-运行时插件-after.png`、`capabilities-1440-平台目录-after.png`、`capabilities-1440-Agent-工具-after.png`
- 390 各页签：`capabilities-390-项目功能包-after.png`、`capabilities-390-Bot-默认-after.png`、`capabilities-390-运行时插件-after.png`、`capabilities-390-平台目录-after.png`、`capabilities-390-Agent-工具-after.png`
- 入口：`capabilities-1440-open-dev.png`；深色：`capabilities-1440-dark.png`、`capabilities-390-dark.png`
- 平台表最终：`capabilities-1440-platforms-final.png`、`capabilities-1920-platforms-final.png`、`capabilities-390-platforms-final.png`

### 未处理

- 真实 demo 只有 1 个 local 平台、1 个插件、2 个功能包；平台目录的多平台连接状态、插件失败、工具真实装配仍由 mock/单测覆盖，等真实适配器和真实项目再复核一遍。
- `CapabilitiesView` 的“声明/授权”卡片仍是静态清单阅读，不在本页做能力开关；真正的运行时装配状态仍应到运行日志、平台接入或 Bot 本体查看。
- 06-E 已全部收口：角色库、宿主设置、作业看板、设计文档；06-F 工坊·Bot 工作台、06-G 模板库与 06-H 工坊·角色库也已完成，06-I 起进入工坊专业面和代码工作区。

## 19. 06-E 完成记录：启动台·角色库（2026-12-03）

### 结论

- 先把“我在哪、这是哪一侧”说清楚：启动台角色库不再写工坊口径，eyebrow 改为 `BOT RUNTIME · ROLE LIBRARY`，说明改为“运行侧角色卡：写回当前 Bot 人设，或填进 Agent 草稿；不改模板库与工具”，返回按钮改为“返回启动台”，真实落点是 `?view=hub&hub=overview`。工坊角色库继续使用 `BOT STUDIO · ROLE LIBRARY` 和“返回工坊总览”。
- 修掉“写回状态串台”：此前 `applied` 只记角色 id，先向 Bot A 写回、再切到 Bot B，按钮仍会显示“已写回人设”，提示也指向旧 Bot。现在切换目标 Bot、开始新的写回、开始保存编辑都会先清空 `applied` 和旧提示；失败不会留下假的“已写回”。
- 把筛选从“假 tab”改成真按钮组：分类容器不再用 `role="tablist"`，按钮不再用 `role="tab"` / `aria-selected`，改为 `role="group"` + `aria-pressed`，和“没有 tabpanel”的真实结构一致。
- 390 页头不再被右侧计数和返回按钮挤成窄条：页头纵向堆叠，右侧动作整行两端对齐；角色说明从约 250px 的 4 行恢复到 362px 宽。触控目标从 26–28px 提到 34px，弹窗关闭按钮从 24px 提到 34px，弹窗输入和保存按钮也补到 34px。
- 弹窗的“简介”从半宽改成整行：1440 下不再只占左半栏、右侧留空；390 下仍保持单列。1440 弹窗尺寸保持 `680×567`，390 弹窗从 `342×661` 变为 `342×693.5`，仍完整落在 844 高视口内。
- 1440 的 6 张卡仍需要页面内部滚动约 89px，但这是“完整可到”，不是原先的“末行被裁且页面不滚”：`.bd-page--roles` 的 `scrollHeight/clientHeight` 为 `899/810`，滚到底后网格底边 848.4，末行两张卡完整可见。

### 改动

- `apps/web/src/features/studio/studio-catalog-head.tsx`
  - `StudioCatalogHead` 新增可选 `backLabel?: string`，默认仍为“返回工坊总览”；角色库可传“返回启动台”。
- `apps/web/src/features/studio/role-library.tsx`
  - 新增 `surface?: 'hub' | 'studio'`，按入口切换 eyebrow、说明和返回文案；根节点加 `bd-page--roles`，供角色库专属响应式规则使用。
  - 新增 `changeTarget()`：切换目标 Bot 时清空 `applied`、`notice`；`applyRole()` 和 `saveEditing()` 开始时也清空 `applied`，失败不保留旧目标状态。
  - 角色分类改为 `role="group"` + `aria-pressed`，移除无对应 tabpanel 的 `tab` 语义。
  - “简介”标签加 `bd-form-grid__full`，在宽屏占满整行。
- `apps/web/src/features/hub/hub-page-view.tsx`
  - 启动台 `roles` 分支传 `surface="hub"`，返回仍走 `onNavigate('overview')`。
- `apps/web/src/styles/hub-pages.css`
  - ≤620px：角色库页头改为纵向堆叠，`.bd-catalog-head__side` 全宽两端对齐；筛选、目标下拉、角色操作按钮最小高度 34px；弹窗关闭按钮 34×34，弹窗内输入/按钮/渠道 chip 最小高度 34px；操作按钮在窄屏改为两列 + 主按钮独占一行。
  - `.bd-persona-dialog__body .bd-form-grid__full` 让简介跨满整行。
- `apps/web/src/features/studio/studio-surfaces.test.tsx`
  - 新增“切换目标 Bot 后清掉上一个目标的写回状态”。
  - 新增“启动台角色库用运行侧口径，并把返回动作落在启动台”。
- `apps/web/src/features/hub/hub-pages.test.tsx`
  - 新增 `HubPageView` 角色库入口：真实渲染 `surface=hub`，点“返回启动台”调用 `onNavigate('overview')`。

### 验证

真实 Chrome（`http://127.0.0.1:1420/?view=hub&hub=roles`，demo：1 个 Bot、6 个角色、5 个分类）：

| 宽度 | 改前页头 / 操作栏 y·高 / 网格 y·高 | 改后页头 / 操作栏 y·高 / 网格 y·高 | 结果 |
|---|---:|---:|---|
| 1920 | 85.9 / 227.9·58.6 / 298.6·421.9 | 85.9 / 227.9·58.6 / 298.6·421.9 | 6 卡 4 列首屏完整，无横向溢出 |
| 1440 | 85.9 / 227.9·58.6 / 298.6·638.8 | 85.9 / 227.9·58.6 / 298.6·638.8 | 页面内部 `899/810`，滚 89 后末行底边 848.4 |
| 1024 | 101.4 / 243.4·58.6 / 314.1·638.8 | 85.9 / 227.9·58.6 / 298.6·638.8 | 说明收短后页头上移 15.5，内部可滚 221 |
| 390 | 154.1 / 290.1·130.6 / 432.8·1289.4 | 125.9 / 275.9·142.6 / 430.6·1289.4 | 页头收 28.2；页面 `1676/754`，可滚 922；文档宽 390 无横向溢出 |

- 1920 首卡 `294×204.9`，1440 `360×204.9`，1024 `342×204.9`，390 `362×204.9`；卡片本身尺寸未改，改的是页头、操作栏和滚动边界。
- 390 触控复核：筛选 34、目标下拉 34、操作按钮 34、弹窗关闭 34、输入 34、保存按钮 34；操作栏因按钮变高从 130.6 增至 142.6，属于可接受的有意代价。
- 390 弹窗：`342×693.5`，`y=75.2 / bottom=768.8`，在 844 高视口内完整可看；1440 弹窗仍为 `680×567`，简介已整行。
- 真实交互：点“返回启动台”落到 `?view=hub&hub=overview`，页面标题为“演示 bot”；点“客服”筛选后剩 2 张卡；六个分类按钮的 `aria-pressed` 为 `true/false`，无 `tab` 角色；打开“编辑人设”弹窗成功。
- 深色 1440/390 与 390 弹窗深色均正常；1440/390 操作筛选与弹窗后控制台无 error。

### 工程闸门

- `pnpm run typecheck`、`lint`（0 errors，6 条既有 hook warning）、`lint:css`、`build`、`check:budget` 全部通过。
- `pnpm test`：106 个文件 / 1,112 个用例通过；定向 `studio-surfaces.test.tsx` 18 个、`hub-pages.test.tsx` 12 个。
- 首屏预算：JS `392,765 B / 400,000 B`；gzip `124,783 B / 130,000 B`；CSS `89,883 B / 94,000 B`。
- 构建产物：`hub-pages` CSS `28.58 kB`（gzip `5.05 kB`）；`hub-pages` JS `22.87 kB`，均不突破预算。

### 截图

- 改前：`audit/ui-10/roles-1920-before.png`、`roles-1440-before.png`、`roles-1440-before-full.png`、`roles-1024-before.png`、`roles-390-before.png`、`roles-390-dialog-before.png`、`roles-1440-filter-before.png`、`roles-1440-dialog-before.png`
- 改后：`audit/ui-10/roles-1920-after.png`、`roles-1440-after.png`、`roles-1440-after-full.png`、`roles-1440-bottom-after.png`、`roles-1024-after.png`、`roles-390-after.png`、`roles-390-bottom-after.png`
- 交互：`roles-1440-filter-after.png`、`roles-1440-dialog-after.png`、`roles-390-dialog-after.png`
- 深色：`roles-1440-dark.png`、`roles-390-dark.png`、`roles-390-dialog-dark.png`
- 指标：`audit/ui-10/before-metrics.json`、`audit/ui-10/after-metrics.json`

### 未处理

- 真实 demo 只有 1 个 Bot；“切换目标 Bot 清空已写回”由单测覆盖，等有第二台真实 Bot 时再做一次端到端点击复核。
- “写回 Bot 人设”仍是直接覆盖当前 persona，没有应用内二次确认；本轮只在运行侧说明和按钮状态上降低误解，是否加确认留到设置/人设批一起定。
- 390 操作栏是 142.6px 的 sticky 栏，滚到列表深处时会遮住卡片顶部一小段；如果后续觉得压迫，可再收成“选中态一行 + 动作一行”或改回非 sticky。
- 06-E 已在第 21/22 节收口：作业看板、设计文档。

## 20. 06-E 完成记录：启动台·宿主设置（2026-12-03）

### 结论

- 先修真实可操作性问题：宿主设置原来是“长表单塞进固定高度卡片”。`.bd-card--embed` 仍有 `max-height: calc(100vh - 240px)` 和 `overflow:auto`，1920/1440/1024/390 的实际内容高度分别为 1113 / 1634 / 1634 / 2048，但卡片只有 840 / 660 / 528 / 604 高；`.settings` 和 `.panel-scroll` 自身没有形成有效滚动，用户只能在一个没有提示的小窗口里滚。
- 现在由页面统一滚动：`HubSettingsPage` 根节点加 `bd-page--settings`，设置页内覆盖 `.bd-card--embed { max-height:none; overflow:visible }`、`.settings { height:auto }`、`.panel-scroll { overflow:visible }`。四档的 `pageScroll` 变为 `1286/990`、`1807/810`、`1807/678`、`2289/754`，卡片/设置面板的 `scrollHeight === clientHeight`，不再嵌套滚动。
- 标题和承诺对齐：页面 h1 从“设置”改为“宿主设置”，eyebrow 从 `SETTINGS` 改为 `HOST SETTINGS`，顶栏副标题从“主题 / 运行 / 设备”改为“主题 / 模型 / 本地指标”，页头副标题改为“外观、启动行为、模型与沙箱、本地指标和版本信息”；删掉本页不存在的“设备设置”承诺，设备授权仍只在代码工作区的设备面板。
- 主题不再悬空：三选一从提示文字下面的一块裸按钮，收进带标题和说明的“外观”分组；分组 `role="group"` + `aria-label="外观"`，主题按钮仍用 `aria-pressed`。1440 下外观卡高 66.1，启动行为从 y252.5 下移到 y277.4；外观卡上方留出 12px，不再贴着外层卡片边框。
- 390 的控件补齐触控尺寸：主题按钮、表单 input/select、导出与保存按钮均为 34px；页面文档宽 390，无横向溢出。外观卡在 390 高 128.1，按钮换行后不再挤在说明文字右侧。

### 改动

- `apps/web/src/features/hub/hub-embedded-pages.tsx`
  - `HubSettingsPage` 根节点加 `bd-page--settings`；eyebrow 改 `HOST SETTINGS`，h1 改“宿主设置”，副标题改为真实内容；懒加载 fallback 改“正在载入宿主设置”。
- `apps/web/src/features/settings/settings-view.tsx`
  - 删除顶部裸提示和三选一按钮块，新增“外观”分组；主题按钮、主题写入失败提示都留在该分组内。
  - `section` 的 `aria-label` 改为“宿主设置”。
- `apps/web/src/styles/settings.css`
  - 新增 `.bd-page--settings` 的滚动边界覆盖；新增外观分组、外观行、说明和主题按钮的局部间距样式。
  - 980px 容器以上把 grid 模板改为 `appearance / left+model / wide` 三段；外观卡横跨整行。
  - ≤620px 把主题按钮、表单控件、操作按钮最小高度提到 34px。
- `apps/web/src/app/botdeck-header.tsx`
  - 宿主设置顶栏副标题改为“主题 / 模型 / 本地指标”。
- `apps/web/src/features/settings/settings-view.test.tsx`
  - 新增“主题按钮收在外观分组里”的语义回归用例。
- `docs/31-frontend-ui-polish-map.md`
  - 第 2 节宿主设置行改为实际内容与设备设置边界；状态行纳入本轮完成。

### 验证

真实 Chrome（`http://127.0.0.1:1420/?view=hub&hub=settings`，demo：1 个 Bot、浏览器 mock）：

| 宽度 | 改前页面滚动 / 卡片滚动 | 改后页面滚动 / 卡片 | 改后外观卡 / 启动行为 y | 结果 |
|---|---:|---:|---:|---|
| 1920 | `990/990` / `1113/838`，max 840 | `1286/990` / `1140/1140`，overflow visible | 197.3·66.1 / 277.4 | 页面可滚 296；卡片不再裁切 |
| 1440 | `810/810` / `1634/658`，max 660 | `1807/810` / `1659/1659`，overflow visible | 197.3·66.1 / 277.4 | 页面可滚 997；关于与事实可到 |
| 1024 | `678/678` / `1634/526`，max 528 | `1807/678` / `1659/1659`，overflow visible | 197.3·66.1 / 277.4 | 页面可滚 1129；不再卡片内滚 |
| 390 | `754/754` / `2048/602`，max 604 | `2289/754` / `2133/2133`，overflow visible | 211.1·128.1 / 353.2 | 页面可滚 1535；文档宽 390 无横向溢出 |

- 1440 滚到底：`pageScrollTop=997`，关于卡 `y393.4 / bottom626.7`，事实列表 `y640.7 / bottom830.9`，均在 900 高视口内；390 滚到底：`pageScrollTop=1535`，关于卡 `y306 / bottom558.5`，事实列表 `y572.5 / bottom781.2`，均在 844 高视口内。
- 390 触控复核：主题按钮 34、表单 input/select 34、导出 34、保存 34；`documentElement.scrollWidth - clientWidth = 0`。
- 深色 1440 / 390 正常；标题、外观卡、输入框和操作按钮均保持对比度。
- 设置页定向测试 16 个用例通过；全量 `pnpm check`：106 个文件 / 1,113 个用例通过。

### 工程闸门

- `typecheck`、`lint`（0 errors，6 条既有 hook warning）、`lint:css`、`build`、`check:budget`、`check:no-any` 全部通过。
- 首屏 JS `392,875 B / 400,000 B`；gzip `124,820 B / 130,000 B`；CSS `89,883 B / 94,000 B`。
- 构建产物：`settings-view` CSS `5.57 kB`（gzip `1.44 kB`）、JS `17.58 kB`（gzip `6.08 kB`），未突破预算。

### 截图

- 改前：`audit/ui-11/settings-1920-before.png`、`settings-1440-before.png`、`settings-1440-before-full.png`、`settings-1024-before.png`、`settings-390-before.png`、`settings-1440-panel-bottom-before.png`、`settings-390-panel-bottom-before.png`
- 改后：`audit/ui-11/settings-1920-after.png`、`settings-1440-after.png`、`settings-1440-after-full.png`、`settings-1440-bottom-after.png`、`settings-1024-after.png`、`settings-390-after.png`、`settings-390-bottom-after.png`
- 深色：`settings-1440-dark.png`、`settings-390-dark.png`
- 指标：`audit/ui-11/before-metrics.json`、`audit/ui-11/after-metrics.json`

### 未处理

- 长表单仍没有分组锚点/固定保存栏；1440 首屏看不到模型组的保存按钮，需要滚到表单底部。是否加 sticky 保存栏或页内目录，留到设置页二次打磨时定。
- 宿主设置页不重复放 `DeviceSettingsCard`：设备授权、会话时长和限时放行仍在代码工作区的设备面板，避免两个入口写同一份宿主设置。
- 真实 demo 只有 1 个 Bot、1 个 local 平台；本地指标为 mock 值，导出 CSV 的真实落盘路径未在本轮重测。
- 06-E 已在第 21/22 节收口：作业看板、设计文档。


## 21. 06-E 完成记录：启动台·作业看板（2026-12-03）

### 结论

- 先修真实状态层级：真实 demo 有 3 个作业、2 条等待；等待行原来把“等待中 / 已超时”塞进灰色 meta 文案里，用户要先读完整行才知道这条等待是否还有效。现在等待结果有独立状态标签：`pending` 中性、`expired` 红色、`fulfilled` 绿色。
- 等待行不再一行挤五段信息：作用域和会话拆到下一行，390 下允许正常换行；状态标签和订单号留在第一行，扫视时先看到“哪条等待、什么结果”。
- 390 页头“刷新”从 32.6px 提到 34px，和其他触控目标对齐；其余宽度三列宽度、卡片结构和数据口径不动，避免把只读看板做成另一套编排画布。
- 真实页面复核：`order-no` 的等待显示“等待中”，`shipping-address` 的等待显示红色“已超时”；390 滚到底后等待卡完整可见。

### 改动

- `apps/web/src/features/workbench/jobs-board-view.tsx`
  - 等待行改为 `wb-item--wait`，新增独立 `wb-tag` 状态标签。
  - 等待 meta 拆成“作用域 / 会话”第二行，390 下可换行。
- `apps/web/src/lib/job-board.ts`
  - 新增 `waitOutcome()`：`fulfilled → ok`、`expired → bad`、其余（含未知值）`neutral`。
- `apps/web/src/styles/mino.css`
  - `.wb-item--wait` 顶部对齐、meta 可换行；`.wb-tag--neutral/bad/ok` 三态；390 作业页头按钮最小高度 34px。
- `apps/web/src/features/workbench/jobs-board-view.test.tsx`
  - 覆盖等待中、已超时、已回应三种标签。
- `apps/web/src/lib/job-board.test.ts`
  - 新增 `waitOutcome()` 的已回应 / 已超时 / 等待中 / 未知值四条用例。
- `docs/31-frontend-ui-polish-map.md`
  - 第 2 节作业看板行改为本轮口径；补本节记录。

### 验证

真实 Chrome（`http://127.0.0.1:1420/?view=hub&hub=board`，demo：3 个作业 / 2 条等待）：

| 宽度 | 复核点 | 结果 |
|---|---|---|
| 1920 / 1440 / 1024 | 三列宽度、作业卡、等待卡结构 | 与改前一致，改动只在等待行状态层级 |
| 820 | 页面 `817/710`，三列各 `237` | 三列仍并排，无横向溢出（`scrollWidth === clientWidth`） |
| 768 | 页面 `817/710`，三列各 `211` | 三列仍并排，无横向溢出 |
| 390 | 页头“刷新” 34px；等待行可换行 | 滚到底等待卡完整可见，`order-no` 显示“等待中”，`shipping-address` 显示红色“已超时” |

- 深色 1440：等待中中性标签、已超时红色标签、卡片边框和底部状态栏对比正常。
- 未改只读边界：页面仍是快照 + 手动刷新，不提供作业操作、自动刷新或筛选。

### 工程闸门

- `typecheck`、`lint`（0 errors，6 条既有 hook warning）、`lint:css`、`check:no-any`、`build`、`check:budget` 全部通过。
- `pnpm exec vitest run`：106 个文件 / 1,117 个用例通过；定向 `jobs-board-view.test.tsx` 6 个、`job-board.test.ts` 13 个。
- 最终首屏预算（与第 22 节共用）：JS `393,411 B / 400,000 B`；gzip `124,924 B / 130,000 B`；CSS `92,565 B / 94,000 B`；`hub-pages` CSS `30.98 kB`。
- 构建产物：`jobs-board-view` JS `5.98 kB`（gzip `2.16 kB`）。

### 截图

- 改前：`audit/ui-12/board-1920-before.png`、`board-1440-before.png`、`board-1024-before.png`、`board-390-before.png`
- 改后：`audit/ui-12/board-1920-after.png`、`board-1440-after.png`、`board-1024-after.png`、`board-390-after.png`、`board-390-bottom-after.png`
- 断点：`board-820-after.png`、`board-768-after.png`（本轮最终 CSS 重采）
- 深色：`board-1440-dark.png`

### 未处理

- 作业看板与工坊“编排”仍是两个入口；本批没有合并或改名，只把看板自身状态讲清楚。
- 390 等待行允许换行后，长会话名会让卡片略高；这是为了保证状态标签和订单号不被压扁，暂不再压成单行省略。
- 页面仍不提供筛选、自动刷新和作业操作；如果后续要做“可操作队列”，应和工坊编排一起定，不在只读看板上叠加半套动作。

## 22. 06-E 完成记录：启动台·设计文档（2026-12-03）

### 结论

- 先修“看不到其他文档”：启动台原来只嵌了 `DocsView`，`DocsSide` 虽然存在却没有任何入口；真实项目有 `README.md`、`hbot.json`、`tsconfig.json` 三份文档，用户只能看到第一份，不能切换。现在 `HubDocsPage` 是“左文档清单 + 右编辑器”两栏，`DocsSide` 在启动台以 `embedded` 模式出现，只显示“文档清单 + N 份”，不再重复页面大标题。
- 再修“编辑器只占半页”：`textarea` 原来固定 `min-height: 240px`，页面只有 409.2px 高，1440/1920 下方留大片空白。现在两栏撑满剩余高度，编辑器 `textarea` 随容器伸展；宽屏把“保存”提到标题右侧，≤980px 改为上下堆叠，≤620px 触控目标 34px。
- 文档清单有了真实选中态：当前文档按钮加 `aria-current="page"`；`DocsView` 嵌入时不再重复 `DOCS` eyebrow。副标题改为“项目根与 docs 目录下的 Markdown / 纯文本 / JSON；与磁盘同一份内容。”，因为 `pickDocs` 实际包含项目根 `README.md`、JSON 和 `docs/`。
- 未保存切换仍是真实确认：在 `hbot.json` 输入临时内容后点 `README.md` 会弹 `alertdialog`；取消后仍停在 `hbot.json`，未保存内容保留。390 弹窗 `358.8×144.4`，完整落在 844 高视口内。

### 改动

- `apps/web/src/features/hub/hub-embedded-pages.tsx`
  - `HubDocsPage` 改为 `.bd-docs > aside.bd-docs__side + section.bd-docs__editor`；懒加载 `DocsSide embedded` 与 `DocsView embedded`。
  - 副标题修正为项目根 + `docs/` 的真实范围；fallback 改为“正在载入设计文档”。
- `apps/web/src/features/workbench/docs-view.tsx`
  - `DocsSide({ embedded })`：嵌入时只显示“文档清单 / N 份”，按钮加 `aria-current="page"`。
  - `DocsView({ embedded })`：嵌入时隐藏重复的 `DOCS` eyebrow；保留未保存确认和保存动作。
- `apps/web/src/styles/hub-pages.css`
  - 新增设计文档页两栏、编辑器撑满、宽屏编辑器头、≤980 上下堆叠、≤620 触控 34px 的规则。
  - 这些规则最终合并进 `hub-pages.css`，不再单独产出 `hub-docs.css`，避免首屏被切成两个 `hub-pages-*` CSS 而触发预算闸门。
- `apps/web/src/features/workbench/docs-view.test.tsx`
  - 新增嵌入清单、`aria-current`、隐藏 `DOCS` eyebrow 用例，现 10 个。
- `docs/31-frontend-ui-polish-map.md`
  - 第 2 节设计文档行改为本轮口径；补本节记录。

### 验证

真实 Chrome（`http://127.0.0.1:1420/?view=hub&hub=docs`，demo：3 份文档）：

| 宽度 | 文档面板 | 左栏 / 编辑区 | textarea | 结果 |
|---|---:|---:|---:|---|
| 1920 | `1212×843.7` | 260 / 940 | `914×724.1` | 两栏撑满，无大片空白 |
| 1440 | `732×663.7` | 260 / 460 | `434×559.6` | 编辑器头从 121.2 收到 66.1，保存按钮在标题右侧 |
| 1024 | `696×531.7` | — / 424 | `398×412.1` | 两栏仍成立，无横向溢出 |
| 820 | `859/710` 页面 | 512 宽 / 编辑区 437 高 | `486×300` | 上下堆叠，侧栏高 278 |
| 768 | `859/710` 页面 | 460 宽 / 编辑区 437 高 | `434×300` | 上下堆叠，侧栏高 278 |
| 390 | 页面 `842/754` | 侧栏 `362×271.6` / 编辑区 `362×412.1` | `340×280` | 无横向溢出，可滚到底 |

- 1440 真实交互：点击第二份 `hbot.json`，标题、选中态和正文都切换；输入 `<!-- tmp -->` 后点 `README.md` 弹出确认，取消后 `hbot.json` 仍 active、临时内容仍在。
- 390 弹窗 `358.8×144.4`，完整落在视口内；390 文档宽 390，无横向溢出。
- 深色：点击“深色主题”后 `data-theme=dark`，文档清单选中态、编辑器、保存按钮和底部状态栏对比正常。
- 820/768 本轮用最终 CSS 重采：侧栏高 278（`max-height: 280px`），不再是旧图的 220；编辑区 437，textarea 300。

### 工程闸门

- 首次全量 `pnpm check` 在最后预算步骤失败：首屏 CSS 期望恰好 1 个 `hub-pages-*`，实际命中 `hub-pages-4jSgx9Ed.css`（2.39 kB）和 `hub-pages-f8ugxnP4.css`（28.58 kB）。根因是 `hub-docs.css` 从 `hub-embedded-pages.tsx` 单独 import，被 Vite 切成第二个首屏 CSS。
- 处理：把设计文档规则合并回 `hub-pages.css`，移除单独 import 并删除 `hub-docs.css`；再次全量 `pnpm check` 通过。
- 最终 `typecheck`、`lint`（0 errors，6 条既有 hook warning）、`lint:css`、`check:no-any`、`build`、`check:budget` 全部通过。
- `pnpm exec vitest run`：106 个文件 / 1,117 个用例通过；定向 `docs-view.test.tsx` 10 个。
- 最终首屏预算：JS `393,411 B / 400,000 B`；gzip `124,924 B / 130,000 B`；CSS `92,565 B / 94,000 B`（entry `61,585 B` + hubPages `30,980 B`）。
- 构建产物：`docs-view` JS `5.29 kB`（gzip `2.09 kB`）；`hub-pages` CSS `30.98 kB`（gzip `5.48 kB`）、JS `23.51 kB`。

### 截图

- 改前：`audit/ui-13/docs-1920-before.png`、`docs-1440-before.png`、`docs-1024-before.png`、`docs-390-before.png`
- 改后最终：`audit/ui-13/docs-1440-after2.png`、`docs-390-after2.png`、`docs-390-bottom-after2.png`；`docs-1920-after.png`、`docs-1024-after.png` 仍为同一结构（初版 after 已被 after2 取代）
- 全页：`docs-1440-after-full.png`、`docs-390-after-full.png`
- 交互：`docs-1440-switched-after.png`、`docs-1440-dialog-after.png`、`docs-390-dialog-after.png`
- 断点：`docs-820-after.png`、`docs-768-after.png`（本轮最终 CSS 重采，侧栏 278）
- 深色：`docs-1440-dark.png`

### 未处理

- 宽屏左栏固定 260px，不做拖拽分栏；当前 3 份文档足够可读，若后续文档名更长或需要并排 Markdown 预览，再评估可调分栏。
- 设计文档只编辑已有文件，不新建/删除文档；空目录、无文档的空态仍由 `DocsView` 原有逻辑承接，本批未新增磁盘写操作。
- 保存仍是显式按钮，不做自动保存；离开/切换未保存确认沿用现有 `alertdialog`，没有改成应用内模态。
- 06-E 到此全部收口；06-F 工坊·Bot 工作台、06-G 模板库、06-H 工坊·角色库已完成，下一批进入 06-I–11（工坊专业面、代码工作区）。

## 23. 06-F 完成记录：工坊·Bot 工作台（2026-12-03）

### 结论

- 先修真实布局问题：1440 和 1024 下，Agent 栏展开后内容列只有 `780 / 744px`，旧的 `@container max-width: 900px` 把 `.bd-dev-layout` 直接改成单列，右侧“这个 Bot 的文件 / 项目摘要 / 资源”掉到 13 张工作面卡之后。1440 页面高 `1388/810`，侧栏从 y997 才开始；用户要滚过整页卡片才能看到文件、健康提示和资源。
- 现在 660–900px 内容列改成 `minmax(0, 1fr) 232px`：主列保持双列卡，侧栏改成单列并与主列同顶。1440 布局 `484 + 232`，页面 `988/810`，侧栏 y307、底边 1026；1024 布局 `448 + 232`，页面 `1013/678`，侧栏同样 y307。相比改前，1440 少滚 400px，1024 少滚 375px。
- 没有把 310px 侧栏硬塞进 484px 主列：232px 是让主卡标题和两行说明仍能放下的下限；1440 主卡 `238×89`、1024 `220×89`，卡片正文没有被裁切。侧栏里的角色扮演路径会用省略号收尾，但按钮 `title` 仍保留完整路径，标签也足以区分角色卡 / 变量 / 记忆。
- 1920 仍保持 `886 + 310` 的宽侧栏，页面 `990/990` 不动；820/768/390 继续内容优先、侧栏在后，避免把文件列表顶到工作面之前。侧栏补了 `aria-label="Bot 文件与项目摘要"`。

### 改动

- `apps/web/src/styles/bot-home.css`
  - 从 `@media (max-width: 1100px)` 里移除 `.bd-dev-layout`，该断点只继续处理 `.bd-bot-home__grid`。
  - 新增 `@container bd-bot-page (min-width: 660px) and (max-width: 900px)`：`.bd-dev-layout` 用 `minmax(0, 1fr) 232px`，`.bd-dev-side` 单列。
  - 保留原有 `max-width: 900px` 的堆叠规则作为小于 660px 的兜底；`.bd-bot-home` 的布局不受影响。
- `apps/web/src/features/bot/bot-dev-home.tsx`
  - `aside.bd-dev-side` 增加 `aria-label="Bot 文件与项目摘要"`，让这个侧栏在辅助技术里有明确名称。
- `docs/31-frontend-ui-polish-map.md`
  - 第 3.1 节 Bot 工作台行改为 06-F 口径；补本节记录。

### 验证

真实 Chrome（`http://127.0.0.1:1420/?view=studio&studio=overview`，demo：1 个 Bot / 13 个工作面）：

| 宽度 | 改前布局 / 页面滚动 / 侧栏 y | 改后布局 / 页面滚动 / 侧栏 y | 结果 |
|---|---:|---:|---|
| 1920 | `886+310` / `990/990` / 307 | `886+310` / `990/990` / 307 | 宽侧栏不变，首屏完整 |
| 1440 | `732` 单列 / `1388/810` / 997 | `484+232` / `988/810` / 307 | 侧栏与主列同顶，少滚 400 |
| 1024 | `696` 单列 / `1388/678` / 997 | `448+232` / `1013/678` / 307 | 侧栏可见，少滚 375 |
| 820 | `512` 单列 / `2164/710` / 1535 | `512` 单列 / `2164/710` / 1535 | 内容优先，行为不变 |
| 390 | `362` 单列 / `2196/754` / 1535 | `362` 单列 / `2196/754` / 1535 | 无横向溢出 |

- 1440 / 1024 的 `.bd-dev-card__body` 标题、说明、meta 均无 `scrollWidth > clientWidth`；文档宽等于视口宽，无全局横向滚动。
- 深色 1440 / 390 与浅色同结构；1440 滚到底 `scrollTop 178`，侧栏顶到 y129、底到 848，文件 / 摘要 / 资源三块都完整可见。
- 1440 真实交互：点“打开项目工作面”落到 `?view=project&studio=overview&surface=workbench`；返回后点“工具与能力”落到 `surface=capability`；`aside` 的 `aria-label` 为“Bot 文件与项目摘要”。
- 820/768 仍是单列主内容、侧栏在 3 段卡片之后；390 仍是内容优先。没有为了缩短移动端总高把文件/摘要强行提到工作面之前。

### 工程闸门

- `typecheck`、`lint`（0 errors，6 条既有 hook warning）、`lint:css`、`check:no-any`、`build`、`check:budget` 全部通过。
- `pnpm exec vitest run`：106 个文件 / 1,117 个用例通过；`bot-home.test.tsx` 14 个。
- 首屏预算：JS `393,411 B / 400,000 B`；gzip `124,930 B / 130,000 B`；CSS `92,565 B / 94,000 B`。
- 构建产物：`bot-home` CSS `15.25 kB`（gzip `2.94 kB`）；`bot-dev-home` JS `12.72 kB`（gzip `4.14 kB`）。

### 截图

- 改前：`audit/ui-14/dev-home-1920-before.png`、`dev-home-1440-before.png`、`dev-home-1024-before.png`、`dev-home-390-before.png`
- 改后：`audit/ui-14/dev-home-1920-after.png`、`dev-home-1440-after.png`、`dev-home-1024-after.png`、`dev-home-820-after.png`、`dev-home-768-after.png`、`dev-home-390-after.png`
- 全页与底部：`dev-home-1440-full-after.png`、`dev-home-1440-bottom-after.png`（滚到底 178px，侧栏完整落到 848）
- 深色：`dev-home-1440-dark.png`、`dev-home-390-dark.png`

### 未处理

- 820/390 仍把侧栏放在 13 张卡之后；这是“内容优先”的有意取舍。若后续认为健康提示太靠后，可以再加一条只在窄屏出现的紧凑状态条，而不是把整块文件列表提前。
- 232px 侧栏下，`.hbot/roleplay/demo-bot...` 这类长路径会省略；完整路径在按钮 `title` 中，标签仍可区分文件。没有为侧栏再加一条横向滚动。
- 1920 的宽侧栏没有改；目前 310px 下文件路径和健康文案更舒展，保持现状。
- 本轮只改布局和侧栏语义，没有新增工作面、Bot 选择器或自动刷新；下一批继续 06-I（工坊专业面）。

## 24. 06-G 完成记录：工坊·模板库（2026-12-04）

### 结论

- 11 张模板卡原来只按 `auto-fill minmax(260px, 1fr)` 排：1920 是 4 列，1440/1024 掉成 `2×360/342`，820/768 掉成单列 `512/460`。同一批卡片在 1440 和 820 上要么太宽、要么一列到底，页面分别到 `1538 / 2678`。
- 现在按内容列宽分档：`640–900px` 排 3 列，`460–639px` 排 2 列，其余继续基础 auto-fill。1440 变 `3×236`、1024 变 `3×224`、1366 变 `3×211`，页面都降到 `1099–1145`；820 变 `2×250`、768 变 `2×224`，页面降到 `1543/1598`。1920 保持 `4×294`，390 保持 `1×362`。
- 页头在内容列 ≤500px 时改为上下两段：说明占满一行，数量与返回落到下一行。390 的说明从被右侧数量/返回挤成 8 行变成 2 行，页头 `154→141`；768 也因此从 117 变成 141，但换来了 2 列卡片和总高 `2694→1598`。
- 规则只挂在模板页的 `.bd-page--templates` 上，角色库继续用原来的 `2×360` / `1×362`，没有被一起改窄。
- 每个“从模板创建”按钮补了带模板名的 `aria-label`（如“从模板创建：对话 / 客服”），11 个按钮在辅助技术里不再同名；创建对话框仍预选对应模板（实测 `chat`）。

### 改动

- `apps/web/src/features/studio/studio-pages.tsx`
  - 模板库根节点补 `bd-page--templates`。
  - 创建按钮补 `aria-label={`从模板创建：${template.name}`}`。
- `apps/web/src/styles/hub-pages.css`
  - `.bd-page--templates` 声明 `container-name: bd-templates` + `container-type: inline-size`。
  - 在 `.bd-catalog-grid` 基础规则之后加两条容器查询：`640–900px` 3 列，`460–639px` 2 列。
  - 在 `.bd-catalog-head__side` 之后加 `max-width: 500px` 的页头两段规则。
- `apps/web/src/app/botdeck-shell.test.tsx`
  - 模板库测试补断言：11 个按钮的无障碍名称都以“从模板创建：”开头。

### 验证

真实 Chrome（`http://127.0.0.1:1420/?view=studio&studio=templates`，11 个模板）：

| 宽度 | 改前卡片列 / 页面滚动 | 改后卡片列 / 页面滚动 | 结果 |
|---|---:|---:|---|
| 1920 | `4×294` / `990/990` | `4×294` / `990/990` | 首屏完整，不动 |
| 1440 | `2×360` / `1538/810` | `3×236` / `1099/810` | 少滚 439px |
| 1366 | `2×323` / `1555/810` | `3×211` / `1145/810` | 少滚 410px |
| 1024 | `2×342` / `1538/678` | `3×224` / `1099/678` | 少滚 439px |
| 820 | `1×512` / `2678/810` | `2×250` / `1543/810` | 少滚 1135px |
| 768 | `1×460` / `2694/810` | `2×224` / `1598/810` | 少滚 1096px；页头两段 |
| 390 | `1×362` / `2748/754` | `1×362` / `2735/754` | 页头 `154→141`，说明 8→2 行 |

- 所有测试宽度：卡片正文、meta、footer 均无 `clipped`，按钮没有越出卡片，文档宽等于视口宽，无横向滚动。
- 1440 真实交互：点第一个“从模板创建：对话 / 客服”，对话框标题“新建项目”，起始模板值为 `chat`，preset 为空；390 对话框 `359×491`，无横向溢出。
- 角色库非回归：1440 仍 `2×360`、页面 `899/810`；390 仍 `1×362`、页面 `1692/754`。
- 深色 1440/390 与浅色同结构；1440 滚到底 `scrollTop 289`，最后两张卡完整可见。

### 工程闸门

- `pnpm check` 全绿：106 个测试文件 / 1,117 个用例；typecheck、stylelint、IPC no-any、build、预算均通过；lint 0 errors、6 条既有 hook warning。
- 首屏预算：JS `393,411 B / 400,000 B`；gzip `124,929 B / 130,000 B`；CSS `93,025 B / 94,000 B`。
- 构建产物：`hub-pages` CSS `31.44 kB`（gzip `5.58 kB`，比 06-F 的 `30.98 kB` 增 `0.46 kB`）；`studio-pages` JS `162.88 kB`（增 `0.06 kB`）。

### 截图

- 改前：`audit/ui-15/templates-1920-before.png`、`templates-1440-before.png`、`templates-1024-before.png`、`templates-820-before.png`、`templates-768-before.png`、`templates-390-before.png`、`templates-390-full-before.png`
- 改后：`templates-1920-after.png`、`templates-1440-after.png`、`templates-1366-after.png`、`templates-1024-after.png`、`templates-820-after.png`、`templates-768-after.png`、`templates-600-after.png`、`templates-390-after.png`、`templates-390-full-after.png`
- 交互：`templates-1440-create-dialog-after.png`、`templates-390-create-dialog-after.png`
- 深色/底部：`templates-1440-dark.png`、`templates-390-dark.png`、`templates-1440-bottom-after.png`
- 角色库非回归：`roles-1440-no-regression.png`、`roles-390-no-regression.png`

### 未处理

- 480 宽度下内容列只有 452px，低于 2 列阈值，仍是 `1×452`；没有为了多塞一列把卡片压到 220px 以下。
- 768 的页头两段和 `11 个模板 · 可创建` / 返回按钮分两行，是有意换来的可读性；若后续觉得页头太高，可只在该宽度保留横排。
- “原型 / 文本骨架 / 宿主暂无对应能力”等诚实口径没有删，模板名和说明继续直说边界。
- 模板库仍没有搜索/筛选；当前 11 个模板一屏可扫，先不引入额外工具栏。
- 本轮只改模板页布局、页头与创建按钮的无障碍名称；创建流程和对话框字段没有重做。06-H 工坊·角色库已完成，见第 25 节。

## 25. 06-H 完成记录：工坊·角色库（2026-12-04）

### 结论

- 角色库只有 6 张卡，但工坊侧原来跟模板库共用 `auto-fill minmax(260px, 1fr)`：1440 排 `2×360`、1024 排 `2×342`，820/768 直接掉成单列 `1×512/460`。1440 页面 `899/810`、1024 `915/678`、820 `1,553/810`、768 原单列约 `1,569/810`，最后两排都要往下滚。
- 06-H 只改工坊侧：内容列 `640–900px` 排 3 列，`460–639px` 排 2 列。1440 变 `3×236`、页面 `810/810`，6 张卡全部落在首屏；1366 变 `3×211`、`810/810`；1024 变 `3×224`、`748/678`，只剩 70px 滚动；820 变 `2×250`、`903/810`，滚动 `743→93`；768 变 `2×224`、`1,011/810`，滚动约 `759→201`。
- 768 内容列只有 460px，页头按容器 ≤500px 改成两段：说明占满一行，`6 个角色 · 可写回人设` 和返回落到下一行。页头 `117→141`，但换 2 列后总高仍少约 558px。
- 1920 保持 `4×294 / 810`；600 保持 `2×280 / 1,025`；390 保持 `1×362 / 1,692`，不为了桌面密度把手机再压窄。
- 角色库组件同时被启动台复用。根部加 `data-surface={surface}`，容器查询只命中 `[data-surface='studio']`；启动台 `hub` 侧仍是 1440 `2×360 / 899`、390 `1×362 / 1,676`，没有跟着改。
- 交互没有改业务路径：点「阿巡」后操作条切换为阿巡；点「客服」筛选剩 2 张卡且选中回到小退；点「编辑人设」打开 `编辑「小退」的人设`，1440 弹窗 `680×567`，390 弹窗 `342×693`，无横向溢出。

### 改动

- `apps/web/src/features/studio/role-library.tsx`
  - 根部补 `data-surface={surface}`，让同一组件可以按工坊/启动台分别布局。
- `apps/web/src/styles/hub-pages.css`
  - `.bd-page--roles[data-surface='studio']` 声明 `container-name: bd-roles` + `container-type: inline-size`。
  - 在 `.bd-catalog-grid` 基础规则之后加两条容器查询：`640–900px` 3 列，`460–639px` 2 列。
  - 在页头基础规则之后加 `max-width: 500px` 的两段布局。
- `apps/web/src/app/botdeck-shell.test.tsx`
  - 工坊角色库断言 `data-surface="studio"`。
- `apps/web/src/features/hub/hub-pages.test.tsx`
  - 启动台角色库断言 `data-surface="hub"`，保护两侧共用组件的布局分界。

### 验证

真实 Chrome（`http://127.0.0.1:1420/?view=studio&studio=roles`，demo 6 个角色）：

| 宽度 | 改前卡片列 / 页面滚动 | 改后卡片列 / 页面滚动 | 结果 |
|---|---:|---:|---|
| 1920 | `4×294` / `810/810` | `4×294` / `810/810` | 不变，首屏完整 |
| 1440 | `2×360` / `899/810` | `3×236` / `810/810` | 6 张全部首屏，少滚 89px |
| 1366 | — | `3×211` / `810/810` | 新增档位，首屏完整 |
| 1024 | `2×342` / `915/678` | `3×224` / `748/678` | 滚动 `237→70` |
| 820 | `1×512` / `1,553/810` | `2×250` / `903/810` | 滚动 `743→93` |
| 768 | `1×460` / 原单列约 `1,569/810` | `2×224` / `1,011/810` | 滚动约 `759→201`，页头两段 |
| 600 | `2×280` / `1,025/810` | `2×280` / `1,025/810` | 不变 |
| 390 | `1×362` / `1,692/754` | `1×362` / `1,692/754` | 不变 |

- 所有测试宽度：卡片标题、简介、边界/渠道、footer 均无裁切；按钮没有越出卡片；文档宽等于视口宽，无横向滚动。
- 1440 卡片高度：第一排 222.5px、第二排 204.9px；1366 第一排 237.5px、第二排 222.5px；3 列下 6 张全部可见。
- 1024 最后一行底部在 `786`，页面可视区底部 `742`，保留 70px 轻滚；没有为了首屏完整把卡片压到 200px 以下。
- 启动台非回归：1440 `2×360`、页面 `899/810`；390 `1×362`、页面 `1,676/754`；返回文案仍是“返回启动台”。
- 深色 1440/390 与浅色同结构；390 弹窗完整可见，渠道 chips 换 3 行，没有遮住保存按钮。

### 工程闸门

- `pnpm check` 全绿：106 个测试文件 / 1,117 个用例；typecheck、stylelint、IPC no-any、build、预算均通过；lint 0 errors、6 条既有 hook warning。
- 首屏预算：JS `393,411 B / 400,000 B`；gzip `124,913 B / 130,000 B`；CSS `93,634 B / 94,000 B`。
- 构建产物：`hub-pages` CSS `32.04 kB`（gzip `5.63 kB`，比 06-G 的 `31.44 kB` 增 `0.60 kB`）；`studio-pages` JS `162.89 kB`（基本不变）。
- CSS 预算只剩 366 B，06-I 若还要加样式，先做删减/懒加载或明确预算调整依据，不先抬阈值。

### 截图

- 改前：`audit/ui-16/roles-1920-before.png`、`roles-1440-before.png`、`roles-1024-before.png`、`roles-820-before.png`、`roles-768-before.png`、`roles-600-before.png`、`roles-390-before.png`、`roles-390-full-before.png`
- 改后：`roles-1920-after.png`、`roles-1440-after.png`、`roles-1366-after.png`、`roles-1024-after.png`、`roles-820-after.png`、`roles-768-after.png`、`roles-600-after.png`、`roles-390-after.png`、`roles-390-full-after.png`
- 交互：`roles-1440-dialog-after.png`、`roles-390-dialog-after.png`
- 深色：`roles-1440-dark.png`、`roles-390-dark.png`
- 启动台非回归：`hub-roles-1440-no-regression.png`、`hub-roles-390-no-regression.png`

### 遗留（25.1 已收口）

- 1024 轻滚 70px、768 滚 201px：25.1 用短屏密度压到 `0`；1440/1366 仍保持正常密度。
- 390 操作条 142.6px：25.1 改成单行、短标签、隐藏副标题，降到 `48px`。
- 写回直接覆盖：25.1 增加确认弹窗；取消不调用 `setBotProfile`，确认后才写入。
- 无搜索：25.1 补“搜索角色”，支持名称 / 职位 / 分类 / 简介 / 边界 / 渠道 / 标签；空结果给清空入口。
- 未验证真实 `bots.json`：25.1 给后端测试补了落盘断言，`bot_profile_set` 写入临时项目的 `bots.json` 后重新读文件校验。
- CSS 预算只剩 366 B：25.1 把角色库专属规则整段移到懒加载的工坊样式，首屏 CSS 降到 `88,200 B`，余量 `5,800 B`。

### 25.1 06-H 收口：角色库短屏密度、搜索与写回确认（2026-12-04）

#### 结论

- 工坊侧按“可用高度”分两档压密度：`600–900px` 宽用 `150px` 高卡片，`901px+` 但高 `≤820px` 用 `163px` 高卡片；简介 2 行、边界/渠道并成一行、footer 收紧。1024 从 `748/678`（滚 70）变 `678/678`，820 从 `903/810`（滚 93）变 `810/810`，768 从 `1,011/810`（滚 201）变 `810/810`，600 从 `1,025/810` 变 `810/810`。
- 390 操作条从 `142.6px` 压到 `48px`：桌面短标签 + 单行排列，目标 Bot 与搜索并排；页面总高 `1,692→1,593`。卡片本身仍是 `362×204.9`，不为了手机密度再压正文。
- 搜索是真实过滤：输入“小退”剩 1 张、计数 `1 个`；输入不存在的词显示空态和“清空搜索”，清空后回到 6 张。
- 写回前先确认：弹窗明确目标 Bot、覆盖字段和“不改 systemPrompt / 模型 / 知识 / 工具权限”；1440 弹窗宽 `440`、390 弹窗 `342×249.3`，无横向溢出。取消后按钮仍是“写回 Bot 人设”，确认后才显示“已写回人设”。
- 启动台侧完全没跟改：`data-surface='hub'` 仍是 1440 `2×360 / 899`、390 `1×362 / 1,676`，操作条仍 `142.6px`，也没有搜索框；两侧只在写回确认上共享行为。
- CSS 预算用“懒加载拆分”解决，不抬阈值：角色库专属规则整段（容器查询、选择态、操作条、人设弹窗、目标/提示）从 `hub-pages.css` 移到 `studio-project.css`，新规则也只进工坊懒加载样式。首屏 CSS `93,634→88,200 B`，余量 `366→5,800 B`；`hub-pages` CSS `32.04→26.61 kB`，`studio-pages` CSS `32.92→41.64 kB`。

#### 改动

- `apps/web/src/features/studio/role-library.tsx`
  - 新增 `searchQuery`：按名称、职位、分类、简介、边界、渠道、标签做小写包含匹配；空结果渲染 `.bd-role-empty`。
  - 新增 `confirming` 与 `confirmRef`：点“写回 Bot 人设”只打开确认弹窗，确认后才走原 `applyRole`；取消/点遮罩关闭，不调用 `getBotProfile` / `setBotProfile`。
  - 操作按钮补动态 `aria-label`（“已填入 Agent”“已写回人设”），窄屏用 `.bd-role-long/.bd-role-short` 切换“编辑 / 填入草稿 / 写回人设”。
  - 卡片简介和 meta 补 `title`，密度压缩后仍能看全文。
- `apps/web/src/styles/studio-project.css`
  - 接手整段角色库样式：容器查询、选择态、操作条、人设弹窗、目标选择与提示。
  - 新增搜索框、空态、确认弹窗、390 单行操作条、短标签、`600–900px` / 短屏两档卡片密度。
- `apps/web/src/styles/hub-pages.css`
  - 移出角色库专属规则（约 `5.9 kB`）；启动台/模板库共享样式不动。
- `apps/web/src/features/studio/studio-surfaces.test.tsx`
  - 写回测试改为“点写回 → 点确认写回”；新增“取消不触写入”的断言。
- `crates/hbot-rpc/src/app/handlers/bots/tests.rs`
  - `bot_profile_set_changes_only_the_profile` 增加真实文件回读：写完后读 `bots.json`，断言 persona 名称和 systemPrompt 已落盘。
- `apps/web/src/app/botdeck-shell.test.tsx` / `apps/web/src/features/hub/hub-pages.test.tsx`
  - 既有 `data-surface` 断言保留，继续保护启动台非回归。

#### 验证

真实 Chrome（`http://127.0.0.1:1420/?view=studio&studio=roles`，demo 1 个 Bot、6 个角色）：

- 1440：`810/810`，卡片 `236×222.5 / 204.9`，搜索框 `220×28`。
- 1024×768：`678/678`，滚动 `0`，卡片 `224×163.3`。
- 820×900：`810/810`，滚动 `0`，卡片 `250×150.3`。
- 768×900：`810/810`，滚动 `0`，卡片 `224×150.3`。
- 600×900：`810/810`，滚动 `0`，卡片 `280×150.3`。
- 390×844：页面 `1,593/754`，操作条 `48px`，卡片 `362×204.9`；目标 Bot `362×34` 一行，搜索 `158.7×34`，三个按钮 `38/58/58×32` 全在操作条内，无横向溢出。
- 交互：搜索“小退”`6→1`；无结果空态；清空 `→6`；写回弹窗出现时 `setBotProfile` 未调用；取消不写入；确认后按钮“已写回人设”。
- 后端：`cargo test -p hbot-rpc bot_profile_set_changes_only_the_profile` 通过；测试内部读回临时项目 `bots.json`，确认 profile 已真实落盘。
- 启动台非回归：1440 `2×360 / 899/810`、390 `1×362 / 1,676/754`，搜索不存在，操作条 `142.6px`。
- 深色 390：搜索框 `rgb(22,27,34)`、卡片 `rgb(22,27,34)`，与主题变量一致。

#### 工程闸门

- `pnpm check`（`apps/web`）：`1,118` 个测试全部通过；lint 0 error、6 条既有 hook warning。
- 首屏 JS `393,411 / 400,000 B`；gzip `124,930 / 130,000 B`。
- 首屏 CSS `88,200 / 94,000 B`（余量 5,800 B）；`hub-pages` CSS `26.61 kB`，`studio-pages` CSS `41.64 kB`。
- 构建产物：`studio-pages` JS `166.09 kB`（06-H 为 `162.89 kB`，+3.20 kB，来自搜索/确认逻辑）。

#### 截图

- `audit/ui-16b/roles-1440-confirm.png`、`roles-390-confirm.png`
- `audit/ui-16b/roles-1440-after.png`、`roles-1024-after.png`、`roles-768-after.png`、`roles-600-after.png`、`roles-390-after.png`
- `audit/ui-16b/roles-390-dark-after.png`

#### 未处理

- 390 仍是单列 6 张卡，总滚动 `839px`；这是手机宽度下的内容量，不再继续压正文。操作条已从 `142.6→48px`，吸顶时占用明显变小。
- 短屏密度下卡片 meta 用省略号，完整文本在 `title` 和“编辑人设”弹窗里；没有为了不截断而恢复滚动。
- 搜索只做工坊侧；启动台角色库保持运行侧原布局，不加搜索，避免再次改变已经验收的 `1×362 / 1,676`。
- 仍未在用户真实 demo 项目上点“确认写回”（避免改 demo 数据）；真实文件落盘由后端临时项目测试覆盖。

## 26. 07 完成记录：工坊专业面 A（2026-12-04）

### 结论

- 五个面统一用同一条 `BoundaryNote` 说明归属：宿主 → 项目清单 → 当前 Bot → 渠道 → 本会话，当前面高亮，并给一句“谁负责什么”。配置优先级固定为“本会话覆盖 → Bot 默认 → 项目清单默认”。
- Bot 本体保留无 Bot / 读取中 / 读失败 / 正常四种状态，四种状态都在边界条下面；头部新增模型来源 chip：`provider / model / baseUrl` 任一非空显示“Bot 覆盖模型”，全空显示“模型跟随宿主”。
- 能力页把第一层页签从“声明 / 授权”改成“声明与授权”，与外层“能力”页签、内部分区标题统一；仍是六个页签，没有新增第二套能力目录。
- 渠道面的嵌入页不再自己滚动，根节点改成 `wb-page--embedded`，由外层卡片负责滚动；渠道编辑器把原先的扁平字段拆成“连接参数 / 密钥（只写不读）/ 账号与范围”三段，端口越界就地报错并把焦点送回 `#channel-port`。
- 会话面标题改成“会话覆盖”，说明里直接写出覆盖优先级；会话行改成上下结构，“管理覆盖”固定在右侧，展开的功能包面板独占下一行。切 Bot 时用请求序号挡住旧请求，旧 Bot 的会话不会晚到覆盖新 Bot。
- 玩家数据面在 `botId` 为空时不再渲染 5 个全 0 KPI 和数据板，只显示“这个项目还没有 Bot”和“打开 bots.json”；切 Bot 先清空快照，失败也不会保留上一个 Bot 的玩家数据。

### 改动

- `apps/web/src/features/workbench/boundary-note.tsx`（新增）
  - 共享归属条：`BoundaryLayer = host | manifest | bot | channel | conversation`；根节点 `aside.wb-boundary`，`aria-label="配置归属与优先级"`。
- `apps/web/src/styles/boundary.css`（新增）
  - 归属条、标签激活态、`wb-surface-stack`；进入懒加载样式，不抬首屏 CSS。
- `apps/web/src/features/workbench/bot-settings-view.tsx`
  - 外层改 `wb-surface-stack`，顶部固定 `BoundaryNote active="bot"`；正文改为条件 `content`，四种状态都保留边界条。
- `apps/web/src/features/hub/bot-detail.tsx`
  - 新增 `modelOverride` 与模型来源 chip；只加 3 行，没有重排原文件。
- `apps/web/src/features/workbench/capabilities-view.tsx`
  - `TAB_LABELS.declared = '声明与授权'`；顶部 `BoundaryNote active="manifest"`。
- `apps/web/src/features/workbench/channels-view.tsx`
  - 根节点 `wb-page wb-page--embedded`，顶部 `BoundaryNote active="channel"`。
- `apps/web/src/features/workbench/channel-editor.tsx`
  - 三段式字段分组；`portInvalid` 时 `aria-invalid` + `aria-describedby`，提交聚焦 `#channel-port`，文案“端口必须是 1..65535 的整数，留空表示不设”。
- `apps/web/src/features/workbench/conversations-view.tsx`
  - 标题 / eyebrow / 优先级文案；`seq` 请求序号；`wb-item--stack`；按钮“管理覆盖”；`setItems(rows ?? [])` 防后端空值把页面打崩。
- `apps/web/src/features/rpg/rpg-players-surface.tsx`
  - 可选 `onOpenCode`；无 Bot 空态；`seq`；切 Bot 清空快照与错误。
- `apps/web/src/features/studio/studio-pages.tsx`
  - 把 `onOpenCode` 传入玩家数据面；只加 1 行。
- `apps/web/src/styles/capabilities.css` / `features.css`
  - 渠道分段与嵌入页滚动、会话行 `wb-item--stack`。
- 测试
  - 新增 `conversations-view.test.tsx`（2 个）；`rpg-players-surface.test.tsx` +2；`channel-editor.test.tsx` +2；`capabilities-view.test.tsx` +1；`studio-surfaces.test.tsx` 增加归属条/模型 chip 断言。

### 验证

- `pnpm check` 全绿：108 个测试文件 / 1,144 个用例；typecheck、eslint、stylelint、IPC no-any、vite build、预算全部通过；lint 0 errors、6 条既有 `react-hooks/exhaustive-deps` warning（`bot-live-trial.tsx` 2、`editor-surface.tsx` 3、`studio-pages.tsx` 1）。
- 首屏预算：JS `394,806 B / 400,000 B`；gzip `125,411 B / 130,000 B`；CSS `89,966 B / 94,000 B`（entry `63,351 B` + hubPages `26,615 B`）。
- 构建产物：`studio-pages` JS `174.58 kB`；`capabilities-view` CSS `7.10 kB`；渠道/会话新增样式进入懒加载 chunk，没有抬首屏预算。
- 视觉审计：最终构建上跑 10 个 Playwright 用例，覆盖 5 个面 × 1440 / 1024 / 390，以及 5 个 1440 深色；全部通过，无页面级横向溢出、无 console/page error；渠道/会话的 `.bd-card--embed > .wb-page--embedded` 内层滚动差均 `<=1`，双滚动已消除。
- 视觉观察：Bot 本体 1440 边界条单行、模型 chip 清楚；390 标签换行但表单下移无溢出。能力 1440 首项“声明与授权”激活；390 六个 tab 换两行。会话覆盖 1440 的“管理覆盖”在右侧，390 行内按钮仍右对齐。玩家数据 1440 显示 mock 的 2 个玩家 / KPI；390 KPI 两列，主内容需滚动但无横向溢出。

### 截图

- `audit/ui-25/settings-1440.png`、`settings-1024.png`、`settings-390.png`、`settings-1440-dark.png`
- `audit/ui-25/capability-1440.png`、`capability-1024.png`、`capability-390.png`、`capability-1440-dark.png`
- `audit/ui-25/channels-1440.png`、`channels-1024.png`、`channels-390.png`、`channels-1440-dark.png`
- `audit/ui-25/conversations-1440.png`、`conversations-1024.png`、`conversations-390.png`、`conversations-1440-dark.png`
- `audit/ui-25/players-1440.png`、`players-1024.png`、`players-390.png`、`players-1440-dark.png`

### 未处理

- 渠道编辑器三段式没有最终构建的浏览器截图：浏览器 mock 的 `FILES` 没有 `bots.json`，渠道面显示“读取 bots.json 失败”；mock 的 `BOT_ID` 是 `demo-bot`，`parseChannels` 要求 UUID，直接补假文件还会撞平台不一致。该面板当前由 `channel-editor.test.tsx` 的三段分组、端口越界用例覆盖，真实桌面项目仍需再点一次“编辑接入”。
- 玩家数据只验证了 mock 的两个玩家和空 Bot 空态；未在真实项目里点“清理对局”，`window.confirm` 仍是后续高风险动作批次。
- 6 条既有 hook warning 不在本批范围；本轮没有新增 warning。
- 本轮没有改后端契约、能力解析顺序或渠道存储格式；只改前端归属表达、命名、空态和异步竞态。
