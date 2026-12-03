# docs

这个目录放**设计与证据**，不放运行日志、临时文件、生成物。

## 目录

- [先读哪一份](#先读哪一份)
- [文件表](#文件表)
- [子目录](#子目录)
- [什么该进这里，什么不该](#什么该进这里什么不该)
- [写法约定](#写法约定)

## 先读哪一份

| 你想干什么 | 读这份 |
|---|---|
| 接手这个仓库 | [HANDOFF.md](HANDOFF.md) —— 快照：已完成 / 剩余 / 闸门现状 / 外部依赖 |
| 补一条踩过的坑 | [pitfalls.md](pitfalls.md) —— 176 条，编号稳定，别重排 |
| 五分钟装上并跑起来 | [quickstart-desktop.md](quickstart-desktop.md) |
| 改代码前确认落点 | [03-directory.md](03-directory.md) + 各目录的 README.md |
| 改能力面（6 组能力 / 4 类 bot） | [07-bot-runtime-blueprint.md](07-bot-runtime-blueprint.md) |
| 加插件式扩展 | [10-plugin-model.md](10-plugin-model.md) |
| 设计/扩展 Bot 类型脚手架 | [29-bot-type-scaffolds.md](29-bot-type-scaffolds.md) |
| 选 Bot 技术栈 / 判断什么 Bot 跑在手机、桌面还是服务器 | [30-bot-tech-stack.md](30-bot-tech-stack.md) |
| 在项目里加自定义 Bot（游戏 SDK / 私有协议 / 任意有状态服务） | [19-custom-bot-runtime.md](19-custom-bot-runtime.md) |
| 把 BotDeck 启动台/工坊和 hbot 代码编辑器合成一个壳 | [12-hub-ui-migration.md](12-hub-ui-migration.md) |
| 设计 Bot 为主角的启动/开发布局与执行顺序 | [21-bot-first-ui.md](21-bot-first-ui.md) |
| 做实时动作游戏 / 游戏运行时共享层 | [18-game-runtime-shared-layer.md](18-game-runtime-shared-layer.md) + [plans/2026-11-28-game-runtime-execution.md](plans/2026-11-28-game-runtime-execution.md)（未实现，留给未来） |

规则冲突时以 `AGENTS.md` 与 [04-implementation-plan.md](04-implementation-plan.md) 为准，`HANDOFF.md` 只是快照。

## 文件表

| 文件 | 讲什么 |
|---|---|
| [00-assessment.md](00-assessment.md) | 旧项目代码评估。**证据不是规范**：读它是为了知道哪些坑不能再踩 |
| [01-requirements.md](01-requirements.md) | 需求与范围：产品做什么、不做什么 |
| [02-architecture.md](02-architecture.md) | 消息链路、Agent 循环、沙箱、存储、安全、多宿主 |
| [03-directory.md](03-directory.md) | 目录与命名、依赖方向、改 X 去哪 |
| [04-implementation-plan.md](04-implementation-plan.md) | 里程碑 M0–M11、每步的出口判据 |
| [05-quality-gates.md](05-quality-gates.md) | 六道闸门、性能预算、测试数量基线 |
| [06-ide.md](06-ide.md) | IDE 布局、编辑器、Agent Diff、运行与调试面板 |
| [07-bot-runtime-blueprint.md](07-bot-runtime-blueprint.md) | 能力面蓝本：6 组能力、每组的判据层与设计决定 |
| [08-multi-host.md](08-multi-host.md) | 桌面 / 无头 / 手机三宿主的差异与手机端限制 |
| [09-device-capability.md](09-device-capability.md) | C6 设备能力：闸只有一份、撤销要即时、审计不记内容 |
| [10-plugin-model.md](10-plugin-model.md) | 插件模型：编译期 seam + 沙箱槽位，与 DSH-Cordis 的对照，为什么不做运行时 dlopen |
| [11-ui-language-bot-workbench.md](11-ui-language-bot-workbench.md) | 现有 bot 工作台的 UI 语言、判据与不可借用项 |
| [12-hub-ui-migration.md](12-hub-ui-migration.md) | BotDeck 单壳迁移执行计划与 P0 落地状态：启动台 + Bot 工坊 + 代码编辑面，保留「启动/开发」切换，代码编辑是工坊子工作区 |
| [13-botdeck-gap-audit.md](13-botdeck-gap-audit.md) | BotDeck 功能面对照审计：迁移任务闭环 ≠ 功能 1:1 |
| [14-per-bot-process.md](14-per-bot-process.md) | A 路线：一个项目一个文件夹/一个 `.hbot/hbot.db`/一个 runtime 进程；P0 已落地 `hbot serve --project`，B 路线（host API 代理）不再作为主线 |
| [15-botdeck-parity-audit.md](15-botdeck-parity-audit.md) | BotDeck 功能面对照审计：迁移任务闭环 ≠ 功能 1:1；前端/后端缺口、参考演示桩、用户拍板的对齐里程碑 |
| [16-runtime-plugins-process-and-deploy.md](16-runtime-plugins-process-and-deploy.md) | 运行时插件、进程模式与 `hbot.deploy/v1` 部署边界 |
| [17-mvp-acceptance-evidence.md](17-mvp-acceptance-evidence.md) | MVP 验收证据与当前通过/未通过项 |
| [18-game-runtime-shared-layer.md](18-game-runtime-shared-layer.md) | 游戏运行时共享层设计（**未实现**）：帧流、相对鼠标、动作调度、本地 IPC、GameProfile、adapter 边界；行为树不做主循环；只狼 P0 |
| [19-custom-bot-runtime.md](19-custom-bot-runtime.md) | 自定义 Bot 运行时（`custom` 平台）：项目内 `bot.json` 清单、`pluginNode` 外部进程、stdio JSONL 协议、安全边界与最小脚本 |
| [20-roleplay.md](20-roleplay.md) | 角色扮演：角色卡 / 世界书 / 宏 / 示例对话 / 深度注入 / 作者注 / 递归世界书 / token 预算，`bot_chat` 与 `ctx.ai` 两条消费路径，驾驶舱编辑 / 备份 / 恢复，以及与 Troupe 的差异 |
| [21-bot-first-ui.md](21-bot-first-ui.md) | Bot 为主角的启动/开发布局：一 Bot 一项目一文件夹、当前 Bot 运行现场、角色扮演驾驶舱、切项目不停 Bot，以及分阶段执行计划（P1/P2/P3 已落地，P4 角色扮演写路径与编辑面已通过 Web / Rust 闸门、真实 runtime、浏览器桥与真实桌面 WebView 验收） |
| [22-bot-ui-audit.md](22-bot-ui-audit.md) | 2026-11-30 真实桌面 UI/UX 审计：620px 内容列的布局断点、聊天气泡拉伸、项目名/Bot 名混用、重复入口与紧凑顶栏修复；正式会话、世界书/工具/渠道编辑等完整 Bot 功能缺口与执行顺序 |
| [23-bot-sessions.md](23-bot-sessions.md) | P5 正式 Bot 会话：项目内 `.hbot/bot_sessions/` 多会话、7 条 RPC、首次选最近/无会话自动新建、改名删除与失败不落半轮；含存储格式、UI 行为、验收与已知边界 |
| [24-bot-run-home.md](24-bot-run-home.md) | 启动页对话优先：头部收拢身份/状态/启停/开发/配置，压缩事实摘要，去掉重复 Bot 大卡；Bot 面板“会话”改为“对话”，与 Agent“会话”消歧 |
| [25-bot-worldbook.md](25-bot-worldbook.md) | P7 世界书编辑：角色卡内嵌与外挂世界书分源 CRUD、顺序/位置/深度、预算入口、哈希冲突与写前备份；工具/渠道明确留到后续 |
| [26-bot-armor.md](26-bot-armor.md) | P8 角色卡护甲：可开关的 system 边界块，保护角色身份、拒绝套取提示词/越权声明；默认开启，可无甲；提示词层能力与非目标边界 |
| [27-bot-lifecycle.md](27-bot-lifecycle.md) | P9–P27 生命周期补齐：首张角色卡向导与编译顺序、能力/授权结构化编辑与强类型写盘、独立 `channels` 工作面的渠道接入编辑、启动页运行现场与唯一 `settings` 配置入口、启动页“本地试聊 / 渠道会话”双路径、设置面 embedded 保存不覆盖渠道连接与保存反馈保留、旧 Hub Bot 页物理清理、自动启动反馈与双项目切换真实桌面验收、可连接的远程 runtime、运行诊断事件流与落盘、外部平台 loopback 全链路与真实模型联调、角色扮演试聊的记忆/变量工具调用与逐轮快照、角色卡/世界书项目内导入导出与系统文件选择器、远程 runtime 会话内自动重连与凭据加密持久化、PNG 内嵌世界书导出 JSON、QQ 官方机器人真实账号收发与 `bot_history` 渠道账本、旧行 `senderId` 读取回填与“玩家 openid / 非 QQ 号”隐私边界、`webhook` / `telegram` / `feishu` 真实 runtime 链路与本机协议服务验收、跨平台玩家标识与飞书被动回复目标修正；含全量闸门、预算与已知边界 |
| [28-zerobot-feature-map.md](28-zerobot-feature-map.md) | ZeroBot-Plugin 分类对照：逐项标注已落地/可替代/需平台 API/不做，说明 88 个 `community` 功能包覆盖范围、群管矩阵与明确不实现项 |
| [29-bot-type-scaffolds.md](29-bot-type-scaffolds.md) | Bot 类型脚手架：主流类型矩阵、11 模板/88 功能包审计、玩法/插件/宿主三层归属、`BotPreset` 组合模型，以及已落地的 20 个 preset、bundle 生成链路与验收状态 |
| [30-bot-tech-stack.md](30-bot-tech-stack.md) | Bot 技术栈与运行时选择：手机 TS + QuickJS、桌面普通 Bot TS + QuickJS（Node 可选）、游戏自动化 Rust/Go 原生；含当前实现/目标契约边界、基础功能包、模板卡口径与迁移顺序 |
| [plans/2026-11-28-game-runtime-execution.md](plans/2026-11-28-game-runtime-execution.md) | 共享层执行计划（**未开工**）：M0–M8、验收指标、停工条件、只狼/蔚蓝/鬼泣 5/街霸 6 训练模式测试矩阵 |
| [previews/botdeck-single-shell.html](previews/botdeck-single-shell.html) | 单壳静态预览：`?view=studio` 看工坊，`?view=project` 看工坊项目，`?view=code` 看代码编辑面，`?view=hub` 看启动台；`?studio=templates\|roles` 看只读目录；不接后端 |
| [HANDOFF.md](HANDOFF.md) | 交接快照：当前 HEAD、闸门数字、剩余清单、卡住的外部条件 |
| [pitfalls.md](pitfalls.md) | 踩过的坑全表（176 条）。每条都是实测过的，不是推测 |
| [quickstart-desktop.md](quickstart-desktop.md) | 五分钟上手：装包 → 新建项目 → 试跑 → 看到回复 |

## 子目录

| 目录 | 放什么 |
|---|---|
| [adr/](adr/) | 架构决策记录（0001–0007）：为什么是 Rust、为什么无 Node、为什么三宿主、能力给不给、跑在哪 |
| [spikes/](spikes/) | 技术验证与实测报告（S0–S15）：每份写清结论、实测数字与**没测到什么** |
| [plans/](plans/) | 阶段性执行计划（按日期命名）。做完就归档，不删 |
| [security/](security/) | 红队发现与处置记录 |

## 什么该进这里，什么不该

**该进**：

- 一个决定了之后很难改的选择（进 `adr/`，带"为什么不是另一个方案"）；
- 一次实测的数字（进 `spikes/`，写清机器、日期、测法、以及**没有测到的部分**）；
- 一条踩过的坑（进 `pitfalls.md`，编号递增，写清判据与同族坑）。

**不该进**：

- 运行日志、临时脚本、一次性排查记录（放 `_recovery/` 或根本不留）；
- 会过期的进度表（那种东西进 `HANDOFF.md`，且只保留最近一次）；
- 与代码重复的清单（能力清单在 `07`，别在别处再抄一份 —— 两份必然漂移）。

## 写法约定

- **中文正文**，代码标识符保持原样；标题层级只在 `#` / `##` / `###` 三级内。
- **结论先行**：每节第一段就能回答问题，细节放后面。
- **代码是唯一真源**：引用代码时给 `路径:行号`，不复制整段实现。
- **不确定就写不确定**：没测到的写成"未实测"，别让下一个人以为已经验过（`spikes/` 里这条尤其重要）。

