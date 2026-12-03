# 30 · Bot 技术栈与运行时选择说明书

> 状态：2026-12-03 定稿。  
> 这份文档只回答一件事：**什么 Bot 用什么技术栈、跑在哪、为什么**。  
> 能力面看 [07-bot-runtime-blueprint.md](07-bot-runtime-blueprint.md)，类型脚手架看 [29-bot-type-scaffolds.md](29-bot-type-scaffolds.md)，自定义运行时看 [19-custom-bot-runtime.md](19-custom-bot-runtime.md)。本文不重复抄能力清单。

## 0. 一句话

**普通 Bot 用 TS + QuickJS，全平台统一；游戏自动化/实时对战用 Rust/Go 原生进程，桌面和服务器跑；手机本地只跑 TS，Python 只在 Android 本地可选，iOS 的 Python/原生一律远程。**

## 1. 运行时矩阵

| Bot 类型 | 默认运行时 | 手机 | 桌面 | 服务器 | 说明 |
|---|---|---|---|---|---|
| 聊天 / 客服 / 社区 / 工作流 | `quickjs`（TS） | 本地 | 本地 | 本地 | 默认路径；同一份 Bot 三端可跑 |
| 需要 npm / Node API 的重 Bot | `node`（可选） | 不支持 | 可选 | 可选 | 只给可信 Bot；独立进程，不用 `node:vm` 当沙箱 |
| 游戏自动化 | `native`（Go/Rust） | 远程/控制台 | 本地 | 本地 | 性能优先；独立进程 + stdio 协议 |
| 实时对战 | `native`（Rust 战斗服 + Go 大厅） | 只做客户端 | 开发/调试 | 本地 | 不跑在 QuickJS，也不跑在手机本地 |
| Python 脚本 Bot | `python`（可选） | 仅 Android 本地 | 可选 | 可选 | iOS 不嵌 CPython；iOS 只能远程 |

## 2. 为什么这样分

### 2.1 聊天 Bot 不是 CPU 密集型

聊天、客服、社区、工作流的瓶颈是模型调用、平台 API 和网络 I/O，不是 JS 解释器。QuickJS 在这类负载上足够，而且它同时满足四个约束：

- 小：几百 KB 级，适合随桌面/手机壳一起分发；
- 可嵌入：进程内运行，不要求用户装 Node/Python；
- 可隔离：每个 Bot 一个 isolate，多 Bot 常驻成本低；
- 跨端一致：桌面、服务器、手机跑同一套语义。

所以普通 Bot 的默认运行时是 `quickjs`，不是“性能最强”，而是“综合成本最低”。

### 2.2 游戏自动化是另一类问题

游戏自动化要的是帧级延迟、稳定尾延迟、直接调 OS/游戏 API。这些不是 QuickJS 的强项，也不该让 JS 解释器进热路径。正确做法是原生进程：

- Go：编译快、交叉编译简单、并发模型适合大厅/调度/工具链；
- Rust：无 GC、尾延迟稳，适合战斗 tick、输入注入、性能敏感路径；
- 两者都编译成独立可执行文件，走 `command + args` + `hbot.custom-bot/v1` stdio 协议，宿主不 `dlopen` 动态库。

### 2.3 手机不是“小电脑”

手机端有三个硬约束，跟语言无关：

- iOS 不允许普通 App 下载/执行会改变功能的原生代码；用户新编译的 Rust/Go 二进制不能本地加载；
- iOS 普通第三方 App 拿不到 JIT entitlement，V8/Node 只能解释执行；
- Android 后台进程会被限制，长期常驻要前台服务 + 常驻通知。

所以手机本地的现实路径是 **TS + QuickJS**；重 Bot、游戏自动化、Python 都走远程/服务器。

## 3. 语言与运行时的关系

“不卡编程语言”指的是 **Bot 协议与 ABI 与语言无关**，不是“一个进程里能跑所有语言”。

| 语言 | 运行方式 | 适用端 | 备注 |
|---|---|---|---|
| TypeScript | SWC 去类型 → QuickJS isolate | 手机 / 桌面 / 服务器 | 默认；无 npm、无 Node API |
| JavaScript | 同上 | 手机 / 桌面 / 服务器 | 与 TS 同一条路径 |
| Go | 编译原生可执行文件 → stdio 子进程 | 桌面 / 服务器 | 游戏自动化优先选它 |
| Rust | 编译原生可执行文件 → stdio 子进程 | 桌面 / 服务器 | 热路径、低延迟 |
| Python | CPython 嵌入（Android）或远程 | Android / 桌面 / 服务器 | iOS 不本地嵌入 |
| C# / C++ | 原生可执行文件或引擎侧进程 | 桌面 / 服务器 | 跟着 Unity/Unreal 走，不单独做宿主运行时 |

## 4. 新建 Bot 怎么选

| 你要做什么 | 选什么 |
|---|---|
| 聊天、客服、社区、审批、提醒 | `quickjs` + `chat` / 对应 preset |
| 需要 npm 包或 Node API，且只在自己电脑跑 | `node`，显式开启，只跑可信代码 |
| 游戏自动化、键鼠/画面/协议自动化 | `native`，Go 起步；热路径换 Rust |
| 实时对战 | 独立 Rust 战斗服 + Go 大厅；手机只做客户端 |
| 手机本地轻 Bot | `quickjs` |
| 手机跑重 Bot / Python | `remote`，连桌面或服务器 |

## 5. 当前实现 vs 目标契约

**这一节是诚实边界：不要把它读成“已经全部实现”。**

| 项 | 当前（2026-12-03） | 目标 |
|---|---|---|
| 普通 Bot 运行时 | TS 模板 → SWC → QuickJS isolate，已实现 | 保持 |
| 桌面安装包 | 不含 Node 运行时 | 保持；Node 只作为可选外部进程 |
| 游戏自动化运行时 | 无通用原生 Bot 运行时；`platform=custom` 只允许 Node | `native` + 通用 `command + args` |
| 运行时字段 | `bots.json` 没有 `runtime` | 增加 `runtime`，取值为 `quickjs` / `node` / `native` / `remote` |
| 基础功能包 | 已加 `basic` 平台基线；preset 自动注入，11 个模板与 blank 项目写共用 `src/basic.ts` | 保持；所有新项目自带 `/ping`、`/关于`、`/我的ID` |
| 手机端 | `docs/08` 设计稿，未写移动代码 | TS + QuickJS 本地；重 Bot 远程 |
| Python | 无 | Android 可选；iOS 远程 |

## 6. 基础功能包 `basic`

所有 preset 生成时自动带一个 `basic` 功能包，不需要每个 bundle 重复声明；11 个模板和 blank 项目则写一份共用 `src/basic.ts`，不经过功能包路由。两条路径都做三件事：

| 命令 | 行为 | 约束 |
|---|---|---|
| `/ping` | 回 `pong`，能算时带 `收到→处理` 毫秒数 | 不依赖任何能力 |
| `/关于` | 回 botId、会话类型、基础命令；有功能包时列出本会话已启用的功能与命令（最多 12 条） | 不读外部数据 |
| `/我的ID` | 私聊回 senderId / conversationId；群聊只提示私聊 | 避免在群里暴露平台 ID |

它是“最小自检面”：新项目生成后，不配模型、不接平台、不开状态，也能验证宿主→运行时→回复这条链路。实现位置：

- `crates/hbot-code/templates/main/basic.ts`：共用实现，模板和 blank 项目直接 import。
- `crates/hbot-code/templates/features/basic/feature.json`：preset 用的功能包清单。
- `crates/hbot-code/templates/features/basic/index.ts`：只把共用实现接到功能包路由，不复制逻辑。
- `crates/hbot-code/src/manifest.rs` 的 `basic_skeleton()`、`scaffold()`、`scaffold_template()`、`scaffold_preset()`。

### 6.1 模板卡必须和模板代码同口径

11 个模板是**文本原型**，不是已交付的完整产品能力。模板卡只能写生成代码真实具备的东西：

- `node` 模板仍是 TS + QuickJS，不生成 Node 运行时；跨语言要走外部进程，不能写成“Node 22 技术栈”。
- `game` 是文本猜数字/战绩，不做实时对战、设备试玩；实时对战按 §2.2 走独立 Rust/Go 服务。
- `voice` 是文本骨架，没有 ASR/TTS、低延迟和打断；`multi-agent` 是单 Bot 关键词路由，没有子智能体编排。
- `embedded` 只演示会话前缀租户隔离，没有配额/计费；`realtime` 是消息驱动，没有传感器/设备流；`stream` 是计数聚合，没有采样/热点调模型；`agent` 是单次 `ctx.ai.complete`，没有工具循环/MCP/预算。
- `chat` 是 20 条本地 FAQ + 模型兜底，不是向量检索；`workflow` 和 `community` 的能力与卡片基本一致。

模板卡在 `apps/web/src/features/studio/studio-catalog.ts`，改模板能力时必须同批改卡片，避免“卡上说有、代码里没有”。

## 7. 迁移顺序

1. **基础功能包**（本次）：`basic` 自动注入所有 preset，先保证每个新 Bot 有可验证的最小闭环。
2. **原生运行时**：把 `pluginNode` 从“只允许 Node”泛化成显式授权的 `command + args`，复用 `hbot.custom-bot/v1`；先桌面/服务器，不碰手机。
3. **运行时字段**：`bots.json` 增加 `runtime`，UI 显示“可运行端”，不匹配时 fail closed，不静默回退。
4. **手机壳**：Tauri 移动 target + QuickJS 本地；重 Bot 走远程 runtime。
5. **Python 可选**：Android 用 Chaquopy 做实验；iOS 只做远程，不承诺本地。

## 8. 验收

- `cargo fmt --all -- --check`
- `cargo test -p hbot-code`
- `cargo check -p hbot-cli`
- 新建任一 preset、模板或 blank 项目，`hbot check` 通过，`/ping`、`/关于`、`/我的ID` 有预期回复。
- 后续加 `runtime` 字段时，补 RPC/前端契约测试；不支持的原生 Bot 在手机上必须明确拒绝。

## 9. 非目标

- 不做“手机本地跑任意用户编译的原生二进制”；
- 不做 iOS 本地 CPython 嵌入；
- 不做运行时 `dlopen` 插件；
- 不做“一个进程跑所有语言”的万能运行时；
- 不把 Node 塞进桌面安装包作为默认依赖。
