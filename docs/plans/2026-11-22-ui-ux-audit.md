# 2026-11-22 Bot UI/UX 系统评估与收敛执行计划

> 用户 2026-11-22 00:20 指示（m17034）：「请围绕 Bot 相关的 UI、UX 和互动方式进行系统设计与评估……按优先级列出需要完善和优化的内容，给出具体改进方案与可落地的交互建议；如缺少现有设计稿，可基于常见 Bot 使用场景进行合理假设并注明假设。」随后 00:52（m17092）：「执行md文件写了吗？」
> 本文是 UI/UX 收敛的**完整任务书**：评估结论 + 八个执行批次，每批自带背景、落点（file:line）、步骤、验收判据与禁止项，**不需要读别的对话**就能开工。
> 决策权在 lead；子代理只在被指派批次内做决定，跨界必须先问。
>
> **执行状态（2026-11-22 02:17）：八个批次全部完成并合流**（九次子代理 + lead 合流，`pnpm --dir apps/web run check` 绿：**69 文件 / 843 用例**，首屏入口 399.48 kB / gzip 124.25 kB）。逐批落地记录见 `docs/HANDOFF.md` 顶部的 2026-11-22 快照与 [pitfalls 150–157](../pitfalls.md)。本轮**刻意不做**两件：① 批次 7 的「打开项目文件选择器」—— `crates/hbot-desktop` 没有 `tauri-plugin-dialog`，`src/lib.rs:409` 写过「不为失败路径多背一个插件依赖」，做它等于新增插件依赖或自己写 `IFileOpenDialog` 的 COM 代码，属「新依赖 / 新 unsafe」，需先决定（当前粘贴路径流程已被 `docs/quickstart-desktop.md` 覆盖）；② 圆角从 3/4 px 提到 11/12 px 会明显改变密度观感，**没有真机截图证据**，视觉验收仍待看（见 §11）。
>
> **执行状态补充（2026-11-22 04:30）**：上面两条「刻意不做」都已解决 —— ① 文件选择器改成**不引依赖、不写 unsafe** 的新契约命令 `dir_list` + Web 内联目录浏览器（`apps/web/src/features/command-palette/directory-browser.tsx`），粘贴路径仍然保留；② 圆角真机复核已做（浅/深 6 张截图，结论是 11/12/18 px 成立，不回退）。另外补做三件：批次 6 的 P1-2 改为 `apps/web/src/lib/job-snapshot.ts` 共享快照缓存（详见 §8 的 P1-2 条目）；批次 2 / 4 的 CDP 真机走查**真的在 Tauri 壳里点了一遍**（并因此抓到两个真 bug，见 §3.3 与 §5.3 的标注）；`AGENTS.md` §6 的 TanStack Query 假描述已改。当前 web 基线 **70 文件 / 854 用例**，首屏入口 403.00 kB / gzip 125.21 kB。

## 0. 评估结论与批次总览

### 0.1 总判断

信息架构（8 面 5 组 / 7 页签 / 首页四段）方向对，Mino 视觉令牌搬对且修得比 Mino 好（白字压橙底从 3.02 提到 5.19）。但有三类系统性问题让体验「乱」：

1. **同一个动作有多个不同源的入口，状态机互相矛盾**（启停四入口、degraded 语义相反、切 bot 日志错位）。
2. **界面给出的「✓ 就绪」比核心真实判据宽，制造假绿灯**（渠道 ws/url、设备字段、清单校验、files:{}）。这是用户感觉「架构没做好」的根源——**Web 侧自己宽松解析，没有和核心共用一道校验**。
3. **跨面跳转与数据刷新断链**，主线「改码→启动→试跑→看回复→排障」走不通（试跑死锁、整页吞跳转、保存不刷新）。

**为什么 Mino 干净**：一条导航轴 + 一个内容槽 + 每屏一个主操作 + 动作返回意图由 ~applyResult()~ 唯一落库重绘 + 12 个令牌一色一义。HBot 有 **4 条导航轴**（活动栏切侧栏 / 整页替换编辑区 / 底部页签 / 命令面板），整页与编辑器抢同一个槽、互相不可见——这是「乱」的结构根源。

### 0.2 假设（已注明）

- 单用户、桌面 Tauri、鼠标为主；主场景 local bot；主任务 = 打开项目→写 handler→启动→试跑→看回复→排障。
- degraded 理解为「在跑但适配器/能力异常」（读码推测，核心未给明确定义）。
- 最小窗口裁切、字重伪合成、Monaco undo 丢失 = **推测/计算，未浏览器复现**（见 §11）。

### 0.3 批次总览

| 批次 | 做什么 | 优先级 | 改代码 | 能否并行 | 核心落点 |
|---|---|---|---|---|---|
| **1** | 启停单一真源 + 删 RunControls | P0-2 | 是 | 与 3 可并行 | ~lib/bot-action.ts~（新）/ ~bottom-panel.tsx~ / ~status-bar.tsx~ / ~home-view.tsx~ |
| **2** | 试跑幂等 + 整页跳转切回 explorer | P0-1/3 | 是 | 与 1 共享 store，串行 | ~tryrun-store.ts~ / ~workspace-store.ts~ |
| **3** | 消灭假绿灯：validateManifest + url + device | P0-6/4/5 | 是 | 与 1 可并行 | ~lib/bot-manifest.ts~ / ~lib/bots-file.ts~ / ~lib/bot-health.ts~ |
| **4** | docs 丢字防护 + 启动失败可见 | P0-7/8 | 是 | 独立 | ~docs-view.tsx~ / ~status-bar.tsx~ |
| **5** | 可达性：对比度令牌 + 焦点环 + 硬编码色 + 边界 | P1-4/5/6/7 | 是（CSS） | 独立 | ~styles/theme.css~ / ~styles/app.css~ / ~styles/mino.css~ |
| **6** | 状态/刷新一致性：切 bot + 轮询 + 保存失效 + 术语 | P1-1/2/3/10 | 是 | 与 2 共享 store，串行 | ~run-store.ts~ / ~home-view.tsx~ / ~lib/bot-health.ts~ |
| **7** | 导航与窗口：字形 SVG + 最小窗口钳制 + 快捷键守卫 + 命令面板兜底 | P1-8/9 + 其余 | 是 | 独立 | ~activity-bar.tsx~ / ~lib/layout.ts~ / ~use-global-keybindings.ts~ |
| **8** | P2 打磨（按钮/圆角/accent 一义/幽灵属性/诚实性/Agent 行为/a11y 补齐） | P2 | 是 | 独立 | ~styles/*~ / ~agent-panel.tsx~ / 各面空态 |

**落地顺序**：1 → 2 → 3 → 4 → 5 → 6 → 7 → 8。批次 1 单点收益最大（一处修掉第三入口/degraded 矛盾/最小窗口空间/术语漂移），先做。批次 3 是「架构」问题的正解：**界面能说✓的，核心也必须说✓**。

## 1. 共同约束（所有批次适用）

### 1.1 环境

- 仓库 ~E:/HBot-Next~；Rust 钉 **1.100.0**（~rust-toolchain.toml~）。本轮以 web 为主，动 Rust 时才跑 cargo 闸门。
- 构建缓存 ~$env:CARGO_TARGET_DIR='E:/hbot-target/gate100'~（主闸门目录；子代理若并行编译用自己的 ~E:/hbot-target/<批次>~）。
- pnpm 必须用 ~D:\node_global\pnpm.cmd~（corepack shim 空壳会报 ~Cannot find module ...pnpm.mjs~，坑 145）。
- 每条 pwsh 先 ~[Console]::OutputEncoding=[Text.Encoding]::UTF8~；长命令 ~run_in_background~ + ~job_output({wait:true})~；日志 ~*>~ 到 ~E:/HBot-Next/_recovery/~ 再单独 ~Select-String~ 读。
- git 不在 PATH，唯一可用 ~D:/Visual Studio/Common7/IDE/CommonExtensions/Microsoft/TeamFoundation/Team Explorer/Git/cmd/git.exe~。**子代理不执行 git**（add/commit/push 由 lead 统一做）。
- 实机验收：dev server ~http://127.0.0.1:5183/~（后台作业 ~pwsh-3b4d27ec62c04404~）+ headless Edge CDP 9223（profile ~_recovery/edge-prof3~）；截图脚本范式见 ~_recovery/cdp-home.mjs~ / ~cdp-verify.mjs~。

### 1.2 不允许做的事

1. **不许为让检查变绿而改断言、加 allow、放宽阈值**。发现问题报告问题。
2. **不许建第二套真相**：状态/文案/校验判据收敛到单一纯函数，多处消费（坑 148/149）。
3. **不许把未验证写成已验证**：每个数字追到一条命令 + 退出码；推测项明确标注。
4. **不许动 Agent 栏视觉**（用户改判「Agent 栏不动」）；批次 8 只改 Agent 行为（gating/跟随），不改气泡样式。
5. **删面/删入口时必须把它「只有它有」的功能搬走**（坑 148）：删 RunControls 前确认 error 渲染已有替代（批次 4 的状态栏 run 错误通道）。
6. 临时物一律 ~_recovery/~（已 gitignore），不留仓库。

### 1.3 提交约定（只约束 lead）

- 每批一个 commit，前缀 ~refactor(web):~ / ~fix(web):~ / ~feat(web):~ / ~docs(ui):~；commit 必须带 ~-c user.name=mobai -c user.email=3253932980@qq.com~。
- commit 前 web 闸门绿：~& 'D:\node_global\pnpm.cmd' --dir apps/web run check~（基线 **55 文件 / 491 用例**，含 tsc + biome + vitest + build）。动 Rust 时加五道 cargo 闸门（基线 **2053 passed / 128 target**）。
- 契约改了同批改三处：dto → ~cargo xtask gen~ → web 消费点（坑 30）。
- 文档数字变了同步 ~README.md~ / ~AGENTS.md~ / ~docs/06-ide.md~ / ~docs/HANDOFF.md~；新坑进 ~docs/pitfalls.md~。
- push 必须带 ~-c http.proxy=http://127.0.0.1:7897~（直连报 Recv failure）；判据只看 ~ls-remote~ 的 sha；CI 查询 curl **直连**（不加 -x）。

### 1.4 证据口径

- **计算**：对比度按 ~styles/theme.css~ 令牌值算 WCAG ~(L1+.05)/(L2+.05)~，含 color-mix/rgba 混合底，非屏幕取色。
- **读码**：源码核对，附 file:line。
- **实测**：浏览器 CDP 走查 / 截图（~_recovery/face3-home*.png~ / ~face2-logs-toolbar.png~，2026-11-21 产物）。
- **推测**：读码推断未复现，必须标注并安排实测。

## 2. 批次 1：启停单一真源（P0-2，单点收益最大）

### 2.1 背景

启停实际有**四入口**：首页大按钮（~home-view.tsx:247-258~）、状态栏药丸（~status-bar.tsx:43-44~）、底部 ~RunControls~（~bottom-panel.tsx:183~ 常驻 7 页签）、试跑 start/stop（~tryrun-store.ts:125/183~）。三处状态机不一致：
- ~home-view.tsx:250~ ~running = status==='running'||status==='starting'~（**不含 degraded**）→ degraded 时大按钮显示「启动 bot」且可点。
- ~status-bar.tsx~ ~canToggle~ 含 degraded → degraded 时药丸显示「停止」。
- ~run-controls.tsx~ ~running=running||starting~ → degraded 时「启动」可点、「停止」禁用。
- starting 过渡态：首页可点「停止」、状态栏禁用（busy）。

**影响**：同一状态三处给相反动作，违反坑 149「过渡态禁用」与 docs/06 §2.1 硬约定 6「启停只有两个入口」；degraded 点「启动」吃核心 ~-32003~。

### 2.2 步骤

1. 新增 ~apps/web/src/lib/bot-action.ts~ 纯函数单一真源：~isRunning(s)=s==='running'||s==='degraded'~；~isBusy(s)=s==='starting'||s==='stopping'~；~canStart(s)=s==='stopped'~；~canStop(s)=isRunning(s)~；~primaryAction(s)→{label:'启动'|'停止',disabled}~；~statusDotClass(s)~（5 态形状词汇，见批次 5）。附单测覆盖 5 态 × 两入口。
2. **删 ~RunControls~**：移除 ~bottom-panel.tsx:183~ 的 ~<RunControls/>~ 与 import；~run-controls.tsx~ 整文件可删（先确认 error 渲染已由批次 4 状态栏通道接管，否则先做批次 4 的 P0-8 再删）。
3. ~home-view.tsx~ 与 ~status-bar.tsx~ 改为消费 ~bot-action.ts~；degraded 统一主动作=停止；过渡态两入口都禁用。
4. 状态文案收敛到 ~bot-action.ts~（修掉「降级/降级运行/bot 降级」三张表，见批次 6 P1-10）。

### 2.3 验收判据

- 单测：5 态下 ~primaryAction~ 与 ~canStart/canStop~ 唯一确定；degraded→停止、starting/stopping→disabled。
- jsdom/CDP：degraded 时首页与状态栏都显示「停止」且一致；底部面板头部不再有启动/停止按钮。
- grep 全 features：~bot.start~/~bot.stop~ 的 UI 触发点只剩首页 + 状态栏 + 试跑（试跑见批次 2）。
- web 闸门绿，用例数 ≥ 491 + 新增。

### 2.4 禁止

- 不许保留 RunControls「只藏不删」；不许在两入口之外再留第三个常驻启停按钮。

## 3. 批次 2：主线流程断点（P0-1 试跑幂等 + P0-3 整页跳转）

### 3.1 背景

- **试跑死锁**（~tryrun-store.ts:117-147~）：~start()~ 无条件 ~bot.start~，bot 已跑→核心 ~-32003~（~bots.rs:106-109~）→~conversationId=null~→~canSend=false~ 永远发不出。用户从首页启动后再点「试跑一条消息」，输入框永久禁用。
- **整页吞跳转**（~App.tsx:227-262~ + ~workspace-store.ts:381-406~）：~page!==null~ 整页替换 EditorArea（连 EditorTabs 卸载）；~openFile/openAt~ **不改 sidebarView**（lead 读全文证实）→ 在首页/看板/文档上点问题/搜索/调试栈帧/Agent Diff 的「打开文件」毫无反应。

### 3.2 步骤

1. ~tryrun-store.ts~ ~start()~ 幂等化：先查 bot 状态，已 running/degraded 跳过 ~bot.start~ 直接取/复用会话；~-32003~ 不当错误（视为「已在跑」继续取会话）。首页「试跑一条消息」携带 botId 意图（外壳注入先例 ~App.tsx:166-176~）。
2. ~workspace-store.ts~ ~openAt/openFile~：若当前 ~sidebarView~ 是整页面（home/board/docs），先 ~setSidebarView('explorer')~ 再打开文件。**导航不变量：跳转必须保证目标可见**。
3. 写一条导航不变量测试：在整页面态调 ~openAt~ 后断言 ~sidebarView==='explorer'~ 且文件已打开。

### 3.3 验收判据

- CDP 走查：首页启动 bot → 点「试跑一条消息」→ 输入框可用 → 注入消息 → 出现回复（主线打通）。
  **2026-11-22 已真机验证**：桌面壳（`--remote-debugging-port=9333`）里点完这一串，`.tryrun` 回复区真的出现「收到：你好，走查」。这一步同时抓到「试跑面板的 bot 列表只在挂载时读一次」的 bug（面板早于项目打开就挂载 → 永远空态），已修 + 两条 jsdom 用例钉住。
- jsdom：整页面态 ~openAt~ 后侧栏切回 explorer、目标文件打开。
- 试跑停止按钮 gating 改 ~conversationId===null~（批次 8 P2 顺带）。

### 3.4 禁止

- 不许把 ~-32003~ 当失败弹错；不许用「先 stop 再 start」绕过（会丢运行态）。

## 4. 批次 3：消灭假绿灯（P0-6 validateManifest + P0-4 url + P0-5 device）

### 4.1 背景（这是「架构没做好」的正解）

共同前提：**界面能说✓的，核心也必须说✓**。Web 侧三处宽松解析给假绿灯：
- **P0-6 清单校验太宽**：~bot-manifest.ts:127-138~ 只查 JSON+name；~bot-health.ts:56-72~ ~manifest!==null→ok~。核心 ~Capabilities~ 是 ~deny_unknown_fields~ 全结构 + ~limits.handlerMs>2000~/~heapMb>64~/平台/entry 逃逸都拒（~crates/hbot-code/src/manifest.rs:113-156~）。→ 界面说就绪，点启动 ~-32002~。
- **P0-4 渠道字段错**：~bots-file.ts:58~ ~ws:text(entry.ws)~，测试 ~bots-file.test.ts:14~ 同错自证；核心 ~config.rs:449~ ~BOT_ENTRY_FIELDS~ 含 ~url~（lead grep 证实）；~docs/quickstart-desktop.md:81~ 用 ~url~。→ 接真平台死路。
- **P0-5 设备字段不存在**：~bot-manifest.ts:89,90,117~ 读 ~capabilities.device~，核心无此字段，设备在 ~permissions.device.sub/apps~（~manifest.rs:312-349~，lead grep 证实）。→ 永远「未声明」，照界面写整项目加载失败。

### 4.2 步骤

1. 新增 ~validateManifest~ 纯函数（~lib/bot-manifest.ts~）对齐核心判据：未知键点名 + 给建议；limits 上限；平台枚举；entry 逃逸。~bot-health.ts~ 的 manifest 项消费它（不再 ~manifest!==null~ 即 ok）。**理想是核心导出判据、Web 复用**；若契约暂不支持，Web 侧镜像核心规则并写「与核心一致」的对账测试。
2. ~bots-file.ts~ 字段 ~ws→url~；测试同步改；渠道面三态显示（有值 / 缺地址报 ~-32002~ / local 不需要）。
3. ~bot-manifest.ts~ 设备改读 ~permissions.device~；区分「声明 / 授权 / 装配」三层语义；能力面与设备授权交叉链接。
4. 顺带修 ~files:{}~ 假声明（~bot-manifest.ts:86-88~ ~record!==null~；核心 ~bot_file.rs:57-69~ ~is_declared~ 要 ~read||write~）。

### 4.3 验收判据

- 单测：未知键 / 超限 / 坏平台 / entry 逃逸 → ~validateManifest~ 报具体错，与核心拒绝口径一致（对账测试）。
- 单测：~bots-file~ 解析 ~url~；缺地址 → 三态报错；local 不需地址。
- 单测：设备从 ~permissions.device~ 读；~capabilities.device~ 不再被引用（grep 零命中）。
- CDP：能力面设备项正确显示声明/授权状态；渠道面填 url 后核心能读到。

### 4.4 禁止

- 不许在 Web 侧再写一份与核心 drifting 的宽松规则；不许保留 ~capabilities.device~ 读取。

## 5. 批次 4：数据安全与反馈（P0-7 docs 丢字 + P0-8 启动失败可见）

### 5.1 背景

- **P0-7 docs 静默丢字**（~docs-view.tsx:129-130~）：save 失败卸载 textarea；切另一篇文档无 dirty 检查直接 ~fs.read→setText~ 覆盖。改了未保存切走即无声消失。
- **P0-8 启动失败不可见**（lead grep 证实）：~runStore.error~ 唯一消费者是 ~run-controls.tsx:23~；状态栏读 ~workspaceStore.error~。底部收起时（首页整页常见）启动失败无任何反馈，违反「不静默吞错」。

### 5.2 步骤

1. ~docs-view.tsx~：切换前若 dirty 弹确认（保存并切换 / 丢弃 / 取消，复用 project-dialog 模式）；save 失败保留 textarea 可编辑 + 错误条（不卸载）。保存按钮恒为「保存」+ ~disabled=!dirty~，「已保存」改用状态提示（批次 8 P2）。
2. ~status-bar.tsx~：增 run 错误通道，同时**读** ~useRunStore(s=>s.error)~ 与 ~workspaceStore.error~（app 层组件可读两 store，不写，合规），并列渲染 ~role=alert~ + dismiss×。**此步必须在批次 1 删 RunControls 之前或同批完成**，否则 error 失去唯一渲染处。

### 5.3 验收判据

- jsdom：docs dirty 切换弹确认；save 失败后 textarea 仍在、内容保留。
  **2026-11-22 已真机验证**（前半）：在桌面壳里改一个字再点另一份文档，出现「这份文档有未保存的修改」确认条，按钮为 取消 / 丢弃 / 保存并切换。save 失败那条仍只有 jsdom 证据。
- jsdom/CDP：底部收起时从首页启动失败 → 状态栏出现 run 错误（role=alert）+ 可 dismiss。
  **2026-11-22 已真机验证**：把 `bots.json` 的 `platform` 改成不存在的 `telegram` 后启动，状态栏出现 `role=alert`：「启动失败：[-32002] … platform = telegram 不认识；允许的取值是 …」。同一轮发现这条文案里带着项目根的绝对路径（违反坑 47），`crates/hbot-rpc/src/app/runtime/config.rs` 的 11 处 `path.display()` 已改成只给文件名的 `file_label()`。

### 5.4 禁止

- 不许 store 互相 setter；状态栏只读不写。

## 6. 批次 5：可达性达标（P1-4/5/6/7）

### 6.1 背景（lead 实测计算）

静态 bg/panel 文字全 ≥4.5✓（agent-5 对）；**失败集中在交互面**（agent-1 对）：

| 前景/背景 | 比值 | 判定 |
|---|---|---|
| 浅 fg-dim / hover | 4.31 | ✗ |
| 浅 fg-dim / active | 4.07 | ✗ |
| 浅 ok / bg | 4.45 | ✗ |
| 浅 accent / hover | 4.41 | ✗ |
| 浅 accent / active | 4.17 | ✗ |
| 浅 accent / soft-mix(#f4e2d5) | 4.12 | ✗ |
| 浅 wb-tag--ok | 3.93 | ✗ |
| 浅 wb-tag--bad | 4.23 | ✗ |
| 暗 wb-tag--bad | 4.38 | ✗ |
| 暗 fg-dim / active | 4.14 | ✗ |
| 浅 --border（部件边界） | 1.27 | ✗（<3） |
| 浅 --border-strong | 1.62 | ✗（<3） |

另：~app.css:691~ ~border-color:#33456b~ 是全文件唯一硬编码十六进制（lead grep 证实），暗色 1.66 几乎不可见；~theme.css:7~ 注释自称无硬编码→失真。~app.css:1880/1929/2924/1078~ 四处 ~outline:none~ 特异性压过全局 ~:focus-visible~，抹掉焦点环。

### 6.2 步骤

1. ~styles/theme.css~ 新增文字档令牌（均已算过达标）：~--ok-text:#176a50~ / ~--danger-text:#a93226~ / ~--accent-on-soft:#a84914~（暗 ~#f39a5c~）；~--fg-dim~ 浅 ~#7a6c60→#73655a~（hover 4.78✓）。
2. ~wb-tag--ok/bad~ 背景 mix 16%→10%（浅 ok 5.64✓ / bad 5.61✓）；~inline-error~ 文字用 ~--danger-text~（5.34✓）；活动栏选中/页签选中/wb-tag--on 用 ~--accent-on-soft~。
3. ~--border-strong~ 浅 alpha .28→.60（3.22✓）、暗 .24→.40（3.39✓），用于输入框/按钮边界；装饰 ~--border~ 可保留低值但卡片保证一条 ≥3:1。
4. 删 ~app.css:1880/1929/2924/1078~ 四处 ~outline:none~，让全局 ~:focus-visible~ 环生效。
5. ~app.css:691~ ~#33456b→var(--accent)~（浅 5.11✓ / 暗 7.20✓）；rgba 字面量换 ~color-mix~；修 ~theme.css:7~ 注释；~theme.css:74~ 注释 10.4 改实测 8.40。
6. starting 状态点改空心 ok 环（与 degraded 空心 warn 同构不同色），~statusDotClass~ 统一（批次 1）。

### 6.3 验收判据

- 对比度回归脚本：上表所有 ✗ 项改后 ≥4.5（文字）/ ≥3（边界），附计算值。
- grep ~app.css~ 零硬编码十六进制；键盘 Tab 到试跑下拉框可见焦点环。

### 6.4 禁止

- 正文 fg/bg 15.52 超 docs/11 Q5 ≤12：**不改实现**，改修订 Q5 注明「≤12 针对深色，浅色暖纸面豁免至 ~16」（单用户、实测可读性好）——这是文档-实现漂移，走文档修订而非改色。

## 7. 批次 6：状态与刷新一致性（P1-1/2/3/10）

### 7.1 背景与步骤

- **P1-1 切 bot 错位**（~run-store.ts:82-85/192~）：~selectBot~ 不调 ~loadLogs~、丢非当前 bot 行；tryrun 独立 ~selectedBotId~。→ 当前 bot 提升全局单一真源（~runStore.botId~ 外壳注入）；~selectBot~ 清缓冲 + ~loadLogs~；tryrun 复用 ~runStore.botId~。
- **P1-2 数字/看板陈旧**（~home-view.tsx:142-166~ 仅挂载取一次）：→ **已落地，未按原方案引 TanStack Query**（`apps/web/package.json` 里没有这个依赖，为 4 个数字背一整套缓存库不划算）：改为 `apps/web/src/lib/job-snapshot.ts` 的共享快照缓存 —— 模块级单一定时器 + 订阅者计数（最后一个退订即停表）+ `invalidate()`（首页在 `botId`/`status` 变化时调用）。loading 与真空分离（~wb-empty role=status~「正在读取…」）保留。2026-11-22 补齐。
- **P1-3 保存不失效**（~workspace-store.ts:624-642~ ~saveActive~ 无刷新）：→ 成功后触发 ~refreshManifest~ + 诊断（核心坑 60 已热重载，Web 要跟上）。
- **P1-10 术语/指路漂移**：状态文案收敛 ~bot-action.ts~（批次 1）；日志级别统一（工具栏中文 vs 行内英文 INFO，实测截图）→ 行内英文 + 形状前缀 ·DEBUG ▸INFO ▲WARN ■ERROR，中文留 aria-label；~jobs-board-view.tsx:136~ 空态「Bot」→「首页」（lead 证实死指引）；~exportsHook~ 正则 ~\bonMessage\b~ 把注释当导出（~bot-health.ts:44-46~）→ 改只扫 export 语句；wait.state/scope 英文原值 → ~waitStateLabel/waitScopeLabel~（沿用 ~jobStateLabel~ 模式）。

### 7.2 验收判据

- jsdom：切 bot 后日志缓冲清空并重载；保存后 manifest 体检刷新；看板空态指「首页」。
- 单测：~exportsHook~ 对含注释 ~// onMessage~ 但无导出的源码返回 false。

## 8. 批次 7：导航与窗口（P1-8/9 + 其余 P1）

### 8.1 步骤

- **P1-8 字形 SVG**：~activity-bar.tsx~ 5 个方格系 ◱⊞▧▤▦ 换 16×16 线性 SVG（房子/插头/文档折角/文件夹树/三列看板，stroke 1.5 currentColor，禁 emoji），保留 ⇄✉✧⚙；不改 48px 宽。
- **P1-9 最小窗口**（计算+推测，需 960×600 实测）：~lib/layout.ts:142~ ~resolveLayout~ 增 ~EDITOR_MIN_WIDTH=320~ + 接收 viewportWidth，钳制 ~sidebar+agent ≤ vw−activityBar−dividers−EDITOR_MIN~，超出优先压 Agent 或自动折叠；底部页签溢出加渐隐/细滚动条（删 RunControls 已释放 ~200px）。
- **快捷键输入守卫**（~use-global-keybindings.ts~）：焦点在 input/textarea/contenteditable 时不触发全局启停（打字 Ctrl+Enter 意外启停）。
- **命令面板兜底**（~command-palette.tsx:63-175~ 手写 17 条）：从键位表 + 面枚举派生，补全 F8/Shift+F8/Shift+Alt+F（~keybindings.ts:45-63~ 无 F8，文档漂移）；search/problems/debug 收进快捷键后首页加「工具入口」行保发现性。
- **打开项目文件选择器**（~project-dialog.tsx~）：~~Tauri .dialog 选目录~~ → **已换方案**：不引 `tauri-plugin-dialog`、不写 COM，新增宿主级只读契约命令 `dir_list`（`crates/hbot-rpc/src/app/commands/dirs.rs`）+ Web 侧内联目录浏览器（`features/command-palette/directory-browser.tsx`）。粘贴路径仍保留（打盘符根比点进去快）。
- **设置面诚实**（~settings-view.tsx:27-30~，lead 证实撒谎）：删「M0 只读/主题 M1」假文案（主题切换已工作）；加跟随系统（~theme.ts:11-13~ DEFAULT light）。
- **体检 goto 带路径**（~bot-health.ts:31~）：「去修」直接打开对应文件而非只换到只读面。

### 8.2 验收判据

- 960×600 实测：底部 7 页签可见/可滚；双栏拖宽编辑区 ≥320px、Agent 不裁切。
- jsdom：输入框聚焦时 Ctrl+Enter 不启停；命令面板含全部键位面。

## 9. 批次 8：P2 打磨（分桶）

- **视觉一致性**：~.button~（r4）几何统一到 ~.wb-btn~（r11/padding6×11/bg-elevated/600）；7 档圆角→4 档（control 11/card 18/row 12/pill 999，新增 ~--radius-row~）；accent 一色多义→只留交互，静态数字用 ~--fg~、INFO 用中性色 + 形状前缀、tryrun 回复边改 ~--border-strong~。
- **CSS 幽灵属性**（agent-3 新发现）：~.wb-stat__num~ 定义两次（~mino.css:153~ color accent + ~:760~ 22px）cascade 按属性合并→每选择器只留一处；补 ~.wb-check--muted{color:var(--fg-dim)}~（现用了但无规则→「下一步」状态不可辨）；修 ~home-view.tsx:6~ 拼写 ~pmtfalls→pitfalls~；删 ~docs/06-ide.md:101-103~ 重复段。
- **诚实性**：首页「在跑的 bot」统计含 degraded（~home-view.tsx:315~）；建议 chip「为什么还启动不了？」触发条件改 ~counts.todo>0~（warn 不阻断，实测 face3-home-running 正在运行仍问）。
- **Agent 行为（不动视觉）**：新会话按钮 ~disabled=sending||approval!==null||edit.status==='pending'~（现点了才报错）；消息流加 follow + 上滚暂停 + 「跳到最新」浮标（镜像 run-log）；删死空态分支。
- **a11y 补齐**：dialog 焦点陷阱；审批 ~role=alertdialog~ + 焦点管理；Diff 块预览；点击目标 ~min-height/min-width:24px~（icon-button/toolbar）；~@media (prefers-reduced-motion:reduce)~ 全局兜底；字重 800→700/600（YaHei 无 800 伪合成）；中文标题去 uppercase + letter-spacing≤.04em。
- **空态下一步**：看板/会话/渠道空态补 wb-btn 动作；loading 与真空分离。
- **工具函数去重**：~formatClock~（~lib/format.ts~）与 ~clockOf~（~lib/job-board.ts~）合并；~LOG_ROW_HEIGHT~/~LOG_LIST_GUTTER~ 移 ~layout.ts~ 或注明虚拟化解耦豁免。

## 10. 验收与汇报口径

- 每批交付：web 闸门 EXIT=0 + 用例数（≥491+新增）+ CDP 截图（~_recovery/face4-*.png~）+ 按批 commit + push sha + CI conclusion。
- 汇报用一张表：**单元 / 状态 / 证据（命令+退出码+数量）/ 未过原因**；加「改了什么 / 证据 / 没做什么 / 风险」。
- 主线终验（CDP 全程）：改码 Ctrl+S → 首页启动 1 击 → 试跑 1 击 + 输入 → 看回复/日志 → 点错误跳源码 → 体检✓与核心一致。

## 11. 已完成核对与仍未验证项

### 11.1 八批完成后已核对的（原「未验证」中的三条已落地）

- **删 RunControls 的前置已满足**：批次 4 的 P0-8（状态栏 `runStore.error` 通道，`app/status-bar.tsx:90-102`）与批次 1 同轮落地，`features/run/run-controls.tsx` 已删且无引用。
- **最小窗口钳制已用测试钉住**（不再是推测）：`lib/layout.test.ts` 覆盖 960/1000/1280/1440/1920，断言编辑区恒 ≥ `EDITOR_MIN_WIDTH = 320`；批次 8 的 `@media (max-width:1100px)` 顺序坑也一并修掉（[pitfalls 155](../pitfalls.md)）。
- **整页切换卸载 Monaco 的 undo 丢失**：确认存在（整页视图走 `App.tsx` 的 `renderPage()` 替换编辑区），本轮未修 —— 修法是保持编辑器挂载、用 CSS 隐藏，代价是首页/看板/文档三个整页在打开时仍持有 Monaco 实例。留下一次决定。
- **字重 800**：已在批次 8 全降 700（`Microsoft YaHei` 没有 800，浏览器会伪合成）。

### 11.2 仍未验证 / 仍有风险

- **圆角变大的观感没有任何截图证据**：`--radius-control` 11px、`--radius-row` 12px 是从 3/4 px 提上来的，密度观感会明显变化；批次 8 只验了构建与对比度，没在真机上看过。需要一次浅/深两套的实机截图复核，判断是否回调到 6/8。
- **degraded 语义**：核心未给明确定义，本文按「在跑但异常」处理（`lib/bot-action.ts` 的 `isRunning` 含 `degraded`）；若核心语义改变需对齐。
- **validateManifest 是镜像不是复用**：核心未导出可供 Web 复用的判据结构，Web 侧镜像 `deny_unknown_fields` 与各条上限（1077 行）。核心加字段时 Web 不会自动红 —— 这是 [pitfalls 150](../pitfalls.md) 记的漂移风险，目前靠人工对账。
- **对比度全为令牌计算值**（含混合底），非屏幕取色；`lib/theme-contrast.test.ts` 是守卫，改色后会红，但屏幕实测（尤其 subpixel 与暗色）仍需人工看一次。
- **样式与行为分家的残余**：批次 8 三路并行，「行为侧引用了但样式表没有的类名」靠 lead 人工 grep 补了 `.agent__jump` 与 `.wb-check--muted`，没有自动化守卫（[pitfalls 157](../pitfalls.md)）。
- **首页轮询只在首页挂载时跑**：多面同时读作业与等待不去重（子代理自报，未修）。

## 12. 参考

- 评估来源：五位专家只读报告（UI 设计师 agent-1/3、UX 架构师 agent-2/4、UX 研究员 agent-5）+ lead 核验（2026-11-22）。
- 既有纪律：~docs/06-ide.md~ §2.1（八面 + UI 预算表 + 七条硬约定）、~docs/11-ui-language-bot-workbench.md~（视觉语言/Q5 对比度）、~docs/pitfalls.md~ 坑 148（一个能力一个入口）/149（首页合并判据）。
- 截图证据：~_recovery/face3-home.png~ / ~face3-home-lower.png~ / ~face3-home-running.png~ / ~face2-logs-toolbar.png~。
