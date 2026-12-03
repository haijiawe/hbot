# 29 · Bot 类型脚手架与插件归属

> 结论先行：主流 Bot 的差异主要不在平台，而在“任务类型”。现有 11 个模板是**交互架构模板**，不是行业类型脚手架；`community` 的 88 个功能包是中文 ACGN 社群样例，不是通用社群/客服套件。  
> “玩法归插件”方向是对的，但要分三层：**玩法进项目功能包，外部工具进运行时插件，平台动作/权限/调度/存储留在宿主**。不建议把每种 Bot 类型做成宿主插件，也不建议每种类型 fork 一份 `main.ts`。  
> 建议用 `BotPreset = 基础模板 + 功能包 bundle + 平台 profile + 人设 + 默认配置` 组合出类型脚手架；当前已落地 20 个 preset，覆盖社群治理、互动娱乐、客服、工具、游戏、订阅、AI 陪伴、企业审批、电商销售、HR/IT 服务台、学习辅导、预约接待、内容创作、CRM、招聘、直播运营与语音客服。

调研日期：2026-12-02。实现状态更新到 2026-12-03；本文保留类型调研与分层判断，实现状态见 §0，落地清单见 §5。

## 0. 实现状态（2026-12-03）

20 个 preset 已落地，生成链路已接通 `project_create.preset` 与 Web 新建项目对话框：

- 元数据：`crates/hbot-code/templates/presets/*.json`（20 个）与 `templates/bundles/*.json`（19 个）。
- 生成器：`hbot_code::manifest::scaffold_preset`；`PRESET_IDS` 与 `TEMPLATE_IDS` 分开，preset 不改现有 11 个架构模板的语义。
- 生成内容：基础模板清单 + bundle 内功能包 + 合并后的能力声明 + 人设 + `preset.json` + 显式 `ROUTED` / `ALWAYS` 的 `src/main.ts`。
- 起步功能包：在原有 `admin`、`support`、`tools`、`shop`、`feed`、`companion` 之外，新增 `moderation`、`kb`、`ticket`、`devtools`、`quest`、`memory`、`workflow`、`commerce`、`team`、`study`、`booking`、`content`、`crm`、`recruiting`、`liveops`、`voice`，共 22 个 preset 专属包，与 `community` 的 88 个示例包分开维护。
- 功能层：原有 6 个 bundle 从 5–11 个包扩到覆盖现有可用包；新增 `community-fun-core`、`community-moderation-core`、`workflow-core`、`commerce-core`、`game-community-core`、`helpdesk-core`、`education-core`、`booking-core`、`creator-core`、`crm-core`、`recruiting-core`、`live-core`、`voice-core`。
- 新建入口：`ProjectCreate` 新增 `preset` 字段（与 `template` 互斥）；Web「新建项目」对话框有「Bot 类型 preset」下拉；CLI 有 `hbot new <dir> [--preset <id>|--template <id>] [--name <name>] [--json]` 与 `hbot presets [--json]`，都直接调用同一份 `manifest`。
- 单一真源：preset 的 id/名称/摘要以 `templates/presets/*.json` 为准；Web 选项表不再自由发挥，`project-presets.test.ts` 会读 JSON 逐项比对 id、名称与摘要，漂移即失败。
- 验证：`cargo test -p hbot-code` 253 单测 + 11 条模板流程测试全过，RPC preset 建项测试通过；`cargo test -p hbot-cli` 13 单测 + 26 条 CLI 集成测试全过；Web `pnpm check` 97 文件/1064 用例、typecheck、build 与预算全过；全部功能包模板 strict TSC 通过。真实平台冒烟仍按 §6 逐项补。

## 1. 主流 Bot 到底有哪些

把 Discord、Telegram、QQ/中文社区、Slack、Teams 的目录和典型案例放在一起看，高频类型可以收敛为 6 个通用家族，再拆出 6 个垂直场景；另外还有 3 个基础设施形态。

| 业务家族 | 典型 Bot | 高频功能 | 主要出现在 |
|---|---|---|---|
| 社群治理 | Dyno、Wick、ProBot、Rose、Group Help、Yunzai 群管 | 入群验证、欢迎、规则、反垃圾、禁言/踢人、角色组、日志、活跃统计、工单 | Discord、Telegram、QQ/OneBot、Feishu |
| 互动娱乐/经济 | MEE6、Tatsu、DuckHunt、Kuroya、Yunzai 签到/钓鱼/抽卡 | 签到、积分、钱包、等级、排行榜、抽卡、骰子、猜谜、宠物、钓鱼、RPG、抽奖 | Discord、Telegram、QQ/OneBot |
| 工具/查询 | 天气、翻译、RSS、GitHub、Steam、B 站、影视、音乐、二维码 | 单命令查询、外部 API、缓存、格式化、文件/图片/语音转换、提醒、待办、日历 | 全平台 |
| AI 对话/角色 | ChatGPT Bot、小 Q、Yunzai AI 问答、角色陪伴 | 多模型、长期记忆、人格、知识库、RAG、工具调用、AI 绘图、语音 | 全平台，QQ/Telegram/Discord/Feishu 都强 |
| 客服/业务服务 | Chatlio、Atlassian Assist、ServiceNow、企业微信客服 | FAQ、知识库、工单、转人工、订单/物流、售前线索、预约、售后、SLA | Slack、Teams、Feishu、WeCom、电商 |
| 内容运营/订阅 | Controller Bot、Channel Help、B 站推送、RSS Bot | 定时发帖、订阅推送、早报/日报、直播提醒、频道分析、多平台同步 | Telegram、Discord、QQ 频道、Feishu |
| 企业工作流 | Teams workflow bot、Slack workflow、Feishu 审批 | 表单、审批、IT Helpdesk、HR 政策、入职、资产、状态查询、审计 | Slack、Teams、Feishu、WeCom、DingTalk |
| 游戏社区 | Statbot、Tatsu、YGOCDB、Warframe、Minecraft | 战绩查询、服务器状态、组队、开黑、赛事、卡组/配装 | Discord、QQ/OneBot |
| 直播/场控 | 抖音直播中控、B 站弹幕机、频道直播 Bot | 弹幕互动、商品讲解、优惠提醒、场控、抽奖、数据看板 | 抖音、B 站、QQ 频道 |
| 电商/销售 | Shopify/电商导购 Bot、GPTBots 销售助手 | 商品推荐、库存、订单、物流、退货、优惠券、线索资格、预约演示 | 独立站、WhatsApp/Telegram、企微 |
| 语音/电话 | Teams 第三方语音 Agent、电话客服 | ASR、TTS、意图识别、预约、转人工、通话摘要 | Teams、电话、语音渠道 |
| 多智能体/嵌入式/实时环境 | 多 Agent、嵌入式多租户、设备控制 | 任务编排、租户隔离、实时状态、设备动作 | 偏架构，不是大众 Bot 类型 |

三个基础设施形态是：**多智能体**、**嵌入式/多租户**、**实时环境/设备控制**。它们是“怎么跑”的形态，不是“做什么”的类型；现有 11 个模板已经覆盖，不需要再按行业拆一遍。

### 1.1 外部目录给出的信号

- Discord 第三方目录把 Bot 分为 Moderation、Music、Utility、Fun、Roleplay、Economy、Ticket、Roles、Level、Logging、Gaming、Anime、Communities 等；目录自报 MEE6 约 2110 万服务器、ProBot 约 1030 万服务器。说明“社群治理 + 娱乐/经济”是最大公约数。
- Telegram 的 HotBots 目录有 19 个分区、117 个子类；按条目数看，Channels & chats（66）、Files & media（61）、AI & neural networks（51）、Utilities（50）、Entertainment & games（46）、Productivity（45）都很靠前。Nidium 还把 Telegram 生态细到 Tap/Clicker、Farming/Idle、Puzzle/Quiz、Board/Card、Group Chat Games、Channel Management、Auto-posting、Channel Analytics、Contests & Giveaways、Monetization。
- QQ/中文社区更直接：QQ 频道“打卡机器人”提供打卡、补打卡、赞一下、点歌、抽红包、提醒；Yunzai 插件索引里高频的是群管、入群验证、点歌、签到/魔晶、抽卡、游戏查询、B 站推送、AI 问答、Web 后台。中文社区的“玩法”几乎都按插件分发，这印证了用户“归到插件”的直觉。
- Slack Marketplace 的分类是 Analytics、Communication、Developer tools、HR and team culture、Productivity、Social and fun、File management、Customer support、Workflow automation、Security and compliance、Marketing、Design、Project management；Teams 的 Bot 类型则是 Custom engine agent、Conversational bot、Notification bot、Workflow bot、Command bot。企业侧的重点明显是**客服、HR、IT、审批、通知**，不是游戏。
- 企业用例侧：客服与支持是最大落地场景之一；常见清单包括 FAQ、工单创建/跟踪、故障排查、密码重置、政策解释、转人工；HR 侧是政策/福利/请假/入职/招聘；销售侧是线索资格、预约演示；电商侧是推荐、库存、支付、物流、退货。

### 1.2 平台差异

同一类型在不同平台的功能重心不同：

| 平台 | 更适合的脚手架 | 原因 |
|---|---|---|
| QQ 官方 / OneBot 11 | 社群管理、互动娱乐、游戏社区、查询工具 | 群聊文化强，签到/点歌/抽卡/游戏查询是刚需；OneBot 覆盖大量存量群 |
| Discord | 社群治理、音乐、等级/经济、游戏社区、Ticket | 目录成熟，Moderation/Music/Economy/Leveling 是标准件 |
| Telegram | 工具、下载/转换、AI、频道运营、抽奖、群管 | 单 Bot 工具属性强，频道/群管理是独立大类 |
| 飞书 / 企业微信 / 钉钉 | 客服/知识库、审批、IT Helpdesk、HR、通知 | 企业身份、组织架构、审批和群机器人能力更完整 |
| Slack / Teams | 客服、工作流、HR、IT、项目管理 | 应用目录和企业集成生态成熟 |
| Webhook / custom | 电商、直播、语音、内部系统对接 | 需要外部事件和私有协议，平台适配层只做传输 |

## 2. 现有仓库覆盖审计

### 2.1 11 个模板是“架构模板”

`crates/hbot-code/src/manifest.rs` 的 `TEMPLATE_IDS` 是：

`chat` / `agent` / `workflow` / `game` / `voice` / `multi-agent` / `community` / `embedded` / `realtime` / `stream` / `node`。

它们只影响 `hbot.json` 的能力声明和 `src/main.ts` 起始代码；其中：

| 模板 | 定位 | 能力声明 | 是否行业类型 |
|---|---|---|---|
| `chat` | 客服/陪聊 | history、kv、ai、notify | 接近“客服/陪聊”，但只有 FAQ + 工单 + 转人工的最小逻辑 |
| `agent` | 任务型 Agent | ai | 否，架构形态 |
| `workflow` | 流程/办理 | kv | 否，架构形态 |
| `game` | 游戏/互动 | kv | 否，架构形态 |
| `voice` | 语音/电话 | 无 | 否，宿主能力未完整 |
| `multi-agent` | 多智能体 | 无 | 否，架构形态 |
| `community` | 社群/常驻 | kv、history | 带 88 个功能包，但内容是 ACGN/文本娱乐样例 |
| `embedded` | 嵌入/多租户 | 无 | 否，架构形态 |
| `realtime` | 实时环境 | kv | 否，架构形态 |
| `stream` | 流式/高频 | kv | 否，架构形态 |
| `node` | 跨语言/协议 | 无 | 否，架构形态 |

所有模板和 blank 项目都会带共用 `src/basic.ts`，因此都有 `/ping`、`/关于`、`/我的ID`；preset 则通过自动注入的 `basic` 功能包提供同一组命令。`embedded` 只演示会话前缀租户隔离，不声明未使用的 `state.kv`。

结论：**11 个模板里只有 `chat` 算半个行业脚手架，`community` 算一个功能包全集样例；其余都是交互架构。** 用户要的“大部分 Bot 类型脚手架”，现在并不存在。

### 2.2 88 个功能包覆盖了什么

`crates/hbot-code/templates/features/` 有 88 个功能包，随 `community` 模板全量下发。它们大致分布：

- 签到/积分/钱包/排行/钓鱼：`checkin`、`wallet`、`rank`、`mcfish`
- 抽卡/抽签/骰子/猜谜/文字游戏：`draw`、`drawlots`、`dice`、`guess`、`handou`、`wordle`、`poker`、`tarot`、`omikuji`、`fortune`、`wtf`
- 群聊互动/文本玩具：`quote`、`pick`、`poll`、`joke`、`tiangou`、`kfccrazythursday`、`reborn`、`cpstory`、`chouxianghua`、`breakrepeat`、`thesaurus`、`emozi`、`emojimix`、`drift_bottle`、`sleep_manage`
- 查询/外部 API：`weather`、`music`、`rss`、`github`、`bilibili`、`bilibiliparse`、`bilicover`、`bilibilipush`、`steam`、`ygocdb`、`ygotrade`、`warframeapi`、`minecraftobserver`、`movies`、`kokomi`、`ymgal`、`hs`、`qzone`
- 图片/语音/媒体：`aiimage`、`realcugan`、`animetrace`、`saucenao`、`tracemoe`、`danbooru`、`jandan`、`gif`、`font`、`midicreate`、`ahsai`、`alipayvoice`、`jptingroom`、`airecord`、`guessmusic`
- 编码/文本工具：`b14`、`base64gua`、`baseamasiro`、`crypter`、`chrev`、`word_count`、`translate`、`nihongo`、`hyaku`、`book_review`、`hitokoto`、`nbnhhsh`、`vtb_quotation`
- 群管/风控/规则：`system`、`rules`、`guard`、`keyword`、`chatcount`
- 其他：`dish`、`novel`、`pig`、`event`、`wantquotes`、`shindan`、`baiduaudit`

### 2.3 关键缺口

对照“主流 Bot 类型”，现有 88 包缺的不是“小玩具”，而是**类型骨架**。下表保留 88 包视角的缺口；其中客服、订阅中心、企业工作流、直播/电商、语音等已在 §5 的 preset 层补了可运行骨架，但仍不接外部平台/ASR/电话：

| 缺口 | 说明 |
|---|---|
| 客服工单/知识库 | `chat` 模板有 FAQ + KV 工单 + 转人工，但不在 88 包里，没有知识库导入、FAQ 管理、工单列表、SLA、客服分配 |
| 群管动作 | 宿主有 `ctx.group.perform`，但功能包只做了 `guard` 文本提醒；没有欢迎、入群验证、角色组、禁言/踢人、操作日志、反刷屏策略 |
| 订阅/定时推送 | 有 `rss`、`bilibilipush` 的单次查询/推送，但没有统一订阅中心、定时摘要、早报、直播提醒、失败重试 |
| 经济系统 | 只有签到积分和钓鱼鱼币的只读汇总，没有账本、商店、背包、交易、任务、成就 |
| 活动运营 | 只有 `poll`，没有抽奖、报名、问卷、赛季、榜单活动 |
| AI 角色/陪伴 | 角色扮演在宿主侧（`docs/20`、`25`、`26`），功能包没有好感度、心情、日常、长期记忆的成品组合 |
| 企业工作流 | 没有表单、审批、IT Helpdesk、HR 政策、资产、审计 |
| 直播/电商 | 没有直播场控、弹幕、商品讲解、订单/物流/售后 |
| 游戏社区 | 有单点查询，没有组队、开黑、赛事、卡组/配装社区 |
| 语音/电话 | `voice` 只有模板壳，宿主 ASR/TTS/电话链路未完整 |

## 3. “归属到插件”怎么落

### 3.1 三层边界

| 层 | 放什么 | 例子 | 谁维护 | 能不能被项目改 |
|---|---|---|---|---|
| 宿主能力（Rust） | 平台动作、权限、会话策略、限流、调度、存储、审计、AI 预算 | `ctx.group.perform`、`ctx.kv`、`ctx.history`、`ctx.ai`、`ctx.notify`、`capabilities.jobs` | 核心仓库 | 不能，只能声明和授权 |
| 运行时插件（`.hbot/plugins/<id>`） | 外部工具、HTTP/命令/显式 Node 传输 | 查快递、调 CRM、调内部 API、跑脚本 | 项目/插件作者 | 可以，但只解决“工具”，不解决命令路由/UI/状态机 |
| 项目功能包（`src/features/<id>`） | 命令、玩法、状态机、功能开关、限流 | 签到、抽卡、点歌、欢迎、验证、工单、商店 | 项目作者 | 可以，是“玩法插件”的主载体 |
| BotPreset（新增） | 类型元数据、基础模板、功能包 bundle、平台 profile、人设、默认配置 | `community-admin`、`support-kb` | 核心仓库/模板作者 | 新建项目时选择，项目内可改 |

这张表是本文最重要的落点：

- 用户说的“插件”，如果指**玩法/命令/状态机**，落到 `src/features/<id>` 功能包。
- 如果指**外部系统连接**，落到 `.hbot/plugins/<id>` 运行时插件。
- 如果指**平台动作/权限/存储/调度**，不能下放到插件，必须留在宿主，否则 `capabilities` 三层判据会失效。

`docs/10-plugin-model.md` §5.1 已经明确：基础能力进宿主，具体玩法进项目；功能包不是第二套插件运行时。`docs/16` 的运行时插件 v1 也是“工具型”的，不承担命令路由和玩法状态。这个边界不要破。

### 3.2 为什么不是“每种 Bot 一个宿主插件”

- 运行时插件 v1 的传输是 `command` / `http` / 显式 `node`，适合“调一个外部能力”，不适合注册命令、维护会话状态、渲染工作面。
- 宿主插件一旦允许任意代码加载，`hbot.json` 的声明、设置、限时会话三层判据全部失去意义；仓库明确不做运行时 dlopen。
- 功能包有 128 个上限、命令全项目唯一、`feature.json` 严格字段、宿主级限流；这些约束是为了可审计，不是为了限制玩法。
- 把类型做成宿主插件，会让平台差异（QQ 群动作、Discord 权限、Telegram 管理员）散落到插件里，无法统一授权和测试。

### 3.3 为什么不是“每种类型一个模板”

新增一个 `TEMPLATE_IDS` 不是只加一个字符串。按 `templates/README.md`，至少要同步：

- `TEMPLATE_IDS`
- `template_manifest_skeleton` 的能力声明
- `template_main_skeleton` 的入口代码
- `template_agents_skeleton` 的说明
- `apps/web` 的模板卡
- 测试、预算、文档

如果每种类型都 fork 一份 `main.ts`，10 个类型就是 10 份入口逻辑、10 份能力声明、10 份说明，必然漂移。**类型脚手架应该是“组合”，不是“分叉”。**

## 4. 建议的脚手架模型

### 4.1 BotPreset 组合

```
BotPreset
  = baseTemplate        // chat / community / game / workflow / agent ...
  + featureBundle       // 该类型默认启用的功能包集合
  + platformProfile     // 目标平台、平台能力差异、默认权限
  + persona             // 人设/语气/边界
  + defaultConfig       // 欢迎语、规则、限流、开关、示例数据
  + acceptance           // 启动、命令、平台冒烟、预算
```

这样 `community-admin` 和 `community-fun` 可以共享 `community` 基础模板，只是 bundle 不同；`support-kb` 和 `commerce-sales` 可以共享 `chat` 基础模板，只是后者多订单/物流功能包。新增类型不需要新增 `main.ts`。

### 4.2 目录建议

```
crates/hbot-code/templates/
  main/                      # 现有 11 个架构入口，不动语义
  features/                  # 现有 88 个功能包，保持单一真源
  bundles/
    community-core.json      # 社群治理
    community-fun-core.json  # 互动娱乐
    community-moderation-core.json # 可执行群管
    support-core.json        # 客服/知识库
    utility-core.json        # 工具/查询
    game-core.json           # 游戏/经济
    game-community-core.json # 游戏社区
    feed-core.json           # 订阅/推送
    companion-core.json      # AI 角色/陪伴
    workflow-core.json       # 企业审批
    commerce-core.json       # 电商/销售
    helpdesk-core.json       # HR/IT 服务台
    education-core.json      # 学习/测验
    booking-core.json        # 预约/排班
  presets/
    community-admin.json
    community-fun.json
    community-moderator.json
    support-kb.json
    utility-query.json
    game-economy.json
    game-community.json
    feed-push.json
    ai-companion.json
    workflow-approval.json
    commerce-sales.json
    hr-helpdesk.json
    it-helpdesk.json
    education-tutor.json
    booking-desk.json
  catalog/
    features.json            # 功能包分类、标签、bundle 归属，不塞进 feature.json
```

要点：

- `feature.json` 保持严格字段，不新增 `category`/`tags`，避免破坏契约。
- 分类、标签、bundle 归属放 `catalog/features.json`，只读，供生成器和 Web 使用。
- `bundles/*.json` 只列功能包 id，不复制源码。
- `presets/*.json` 只写组合和默认配置，不复制 `main.ts`。
- 生成时从 `features/` 复制被选中的目录，不把 88 个全量下发。

### 4.3 `preset.json` 草案

```json
{
  "id": "community-admin",
  "name": "社群管理 Bot",
  "summary": "入群验证、欢迎、规则、反垃圾、禁言/踢人、日志与活跃统计",
  "baseTemplate": "community",
  "featureBundle": "community-core",
  "targetPlatforms": ["qq_official", "onebot11", "discord", "telegram", "feishu"],
  "verifiedPlatforms": [],
  "persona": "管理员助手：短句、先结论、动作前说明影响",
  "defaultConfig": {
    "welcome": { "enabled": true, "text": "欢迎 {name}，先看 /规则" },
    "guard": { "enabled": true, "mode": "observe" }
  },
  "checks": ["hbot check", "web build", "platform smoke"]
}
```

注意：

- `targetPlatforms` 是“计划支持”的列表，不是“已验证”；`verifiedPlatforms` 由真实平台冒烟结果填入，没有适配器或没测过的平台不要写进 `verifiedPlatforms`。
- `defaultConfig` 只写默认值，不写密钥；密钥仍走渠道配置。
- 破坏性动作默认关闭或 `observe`，例如禁言/踢人必须显式开启，且需要 `capabilities.group` 白名单。
- `chat` 模板的 `capabilities.notify.conversation` 是占位符；生成客服 preset 时必须让用户填管理员群/会话，或先不声明 `notify`、把转人工降级为记录工单。
- `persona` 只影响提示词和回复风格，不改变权限。

### 4.4 生成流程

1. 解析 `preset.json`，校验 `baseTemplate` 存在、bundle 存在、功能包 id 存在。
2. 走现有 `scaffold_template(dir, name, baseTemplate)` 生成基础项目。
3. 从 `features/` 复制 bundle 内功能包到 `src/features/<id>/`；不复制 `community` 全量。
4. 合并 bundle 内功能包的 `capabilities`，与基础模板能力求并集，写入 `hbot.json`；只写实际需要的，不默认全开。
5. 写 `preset.json` 副本、项目 README、AGENTS 说明、示例配置。
6. 跑 `hbot check`；有平台凭据时跑一条入站/出站冒烟。
7. Web 端从同一份 `preset.json` 生成模板卡，不另写一份描述。

## 5. 已落地的 20 个 preset

| Preset | 基础模板 | 功能包 bundle | 默认功能包（数量） | 目标平台 |
|---|---|---|---|---|
| `community-admin` 社群管理 | `community` | `community-core` | `system`、`rules`、`guard`、`keyword`、`chatcount`、`admin`、`poll`、`event`（8） | QQ/OneBot、Discord、Telegram、Feishu |
| `community-fun` 社群互动 | `community` | `community-fun-core` | 投票、抽签、骰子、抽卡、猜词、语录、漂流瓶、睡眠、菜谱、小说、聊天统计等 40+ 互动包 | QQ/OneBot、Discord、Telegram |
| `community-moderator` 社群治理（可执行群管） | `community` | `community-moderation-core` | `system`、`rules`、`guard`、`keyword`、`chatcount`、`admin`、`moderation`、`poll`、`event`、`breakrepeat`（10） | QQ/OneBot、Discord、Telegram、Feishu |
| `support-kb` 客服/知识库 | `community` | `support-core` | `support`、`kb`、`ticket`（3，`support` 常驻） | Feishu、WeCom、DingTalk、QQ、Telegram、Discord |
| `utility-query` 工具/查询 | `community` | `utility-core` | 天气、翻译、RSS、GitHub、B 站、Steam、影视、点歌、游戏查询、图片/语音工具、`devtools` 等 40 个 | 全平台 |
| `game-economy` 游戏/经济 | `community` | `game-core` | 签到、钱包、排行榜、钓鱼、抽卡、骰子、猜词、扑克、塔罗、商店、`quest`、抽签、运势等 18 个 | QQ/OneBot、Discord、Telegram |
| `game-community` 游戏社区 | `community` | `game-community-core` | `system`、`team`、Steam、Warframe、Minecraft、游戏王、炉石、原神资料、扑克、骰子（11） | QQ/OneBot、Discord、Telegram |
| `feed-push` 订阅/推送 | `community` | `feed-core` | `rss`、`bilibilipush`、`github`、`weather`、`feed`、`bilibiliparse`、`bilicover`、`qzone`（8） | Telegram、Discord、Feishu、QQ |
| `ai-companion` AI 陪伴 | `community` | `companion-core` | `companion`、`memory`、`sleep_manage`（3，`companion` 常驻） | QQ、Telegram、Discord、Feishu |
| `workflow-approval` 企业审批 | `workflow` | `workflow-core` | `system`、`workflow`、`event`（3） | Feishu、WeCom、DingTalk、Telegram、Discord |
| `commerce-sales` 电商/销售 | `workflow` | `commerce-core` | `system`、`support`、`commerce`（3，`support` 常驻） | Webhook、QQ、Telegram、Feishu、WeCom |
| `hr-helpdesk` HR 服务台 | `workflow` | `helpdesk-core` | `system`、`support`、`kb`、`ticket`、`workflow`、`event`（6，`support` 常驻） | Feishu、WeCom、DingTalk、Telegram |
| `it-helpdesk` IT 服务台 | `workflow` | `helpdesk-core` | 同 `hr-helpdesk`（6，`support` 常驻） | Feishu、WeCom、DingTalk、Telegram、Discord |
| `education-tutor` 学习辅导 | `community` | `education-core` | `system`、`study`、`kb`、`memory`（4） | QQ/OneBot、Telegram、Discord、Feishu |
| `booking-desk` 预约接待 | `workflow` | `booking-core` | `system`、`booking`、`event`、`support`（4，`support` 常驻） | Feishu、WeCom、QQ、Telegram |
| `content-creator` 内容创作 | `stream` | `creator-core` | `system`、`content`、`feed`（3） | Telegram、Discord、Feishu、QQ |
| `crm-desk` CRM/销售 | `workflow` | `crm-core` | `system`、`crm`、`support`（3，`support` 常驻） | Feishu、WeCom、DingTalk、Telegram、Webhook |
| `recruiting-desk` 招聘/面试 | `workflow` | `recruiting-core` | `system`、`recruiting`（2） | Feishu、WeCom、DingTalk、Telegram |
| `live-ops` 直播运营 | `stream` | `live-core` | `system`、`liveops`（2，`liveops` 常驻） | QQ/OneBot、Telegram、Discord、Webhook |
| `voice-agent` 语音客服 | `voice` | `voice-core` | `system`、`voice`、`ticket`、`kb`（4，`voice` 常驻） | Feishu、WeCom、DingTalk、Telegram、Webhook |

共同约定：

- 20 个 preset 都只复制 bundle 内的功能包；`community` 架构模板本身仍保持 88 包全量，兼容现有项目与测试。
- 类型层和功能层一起扩：不是每个行业只放 5 个“基础内容”，而是把现有可用包按类型纳入 bundle，再补缺失的业务包。
- 破坏性群管动作默认不执行：`community-moderator` 声明 `group.mute/unmute/kick/recall`，但 `moderation.observeOnly` 默认为 `true`，只写管理记录；改配置后才调用 `ctx.group.perform`。
- `support` 与 `ticket` 共用 `tickets:<conversationId>` 数组；`support` 建单会同时写单条 `ticket:` 和数组，`ticket` 包能直接列出。`kb` 的自定义条目也会被 `support` 优先读取。
- `workflow` / `commerce` / `game-community` / `study` / `booking` / `content` / `crm` / `recruiting` / `liveops` 只做本地 KV 台账：不接真实审批、支付、物流、赛事、学校、日历、内容平台、外部 CRM、招聘网站或直播平台事件；`verifiedPlatforms` 保持空。
- `workflow` 的审批人、`support` 的客服名单、`commerce` 的运营名单、`study` 的出题人、`booking` 的排班管理员、`content` 的运营、`crm` 的销售管理员、`recruiting` 的招聘管理员、`liveops` 的直播运营、`voice` 的语音客服管理员默认都是空数组；开箱只能查看/发起/写稿，不能审批/认领/排班/发布/开播/改话术，需在项目配置里显式填人。
- `study` 有 7 条命令：`出题`、`答题`、`学习计划`、`学习进度`、`添加题目`、`删除题目`、`错题`；`booking` 有 6 条命令：`预约`、`我的预约`、`取消预约`、`预约列表`、`排班`、`删除时段`。两者都只写本地 KV，TTL 不超过宿主 30 天上限。
- `content` 有 10 条命令：`选题`、`选题列表`、`写稿`、`排期`、`内容日历`、`发布清单`、`标记发布`、`内容复盘`、`内容统计`、`删除内容`；`crm` 有 12 条命令：`客户列表`、`新增客户`、`客户详情`、`跟进客户`、`推进客户`、`预计金额`、`成交客户`、`输单客户`、`销售漏斗`、`我的客户`、`分配客户`、`删除客户`。
- `recruiting` 有 12 条命令：`职位列表`、`发布职位`、`关闭职位`、`候选人列表`、`新增候选人`、`候选人详情`、`安排面试`、`面试反馈`、`推进候选人`、`招聘漏斗`、`面试日程`、`删除候选人`；`liveops` 有 13 条命令：`开播`、`直播看板`、`上讲解`、`讲解清单`、`删除讲解`、`弹幕抽奖`、`抽奖开奖`、`直播数据`、`下播`、`直播复盘`、`场控`、`场控列表`、`删除场控`。
- `voice` 有 10 条命令：`语音菜单`、`语音工单`、`语音回复`、`回拨`、`回拨队列`、`认领回拨`、`完成回拨`、`语音话术`、`语音状态`、`删除回拨`；`语音工单` 与 `ticket` 共用 `tickets:<conversationId>` 台账，`语音回复` 走 `ctx.sendAudio`，需要 `capabilities.send`。
- `hr-helpdesk` 与 `it-helpdesk` 共用 `helpdesk-core`，差异在目标平台、人设和默认配置：HR 不接 HR 系统，IT 不接监控/资产系统；需要更深行业动作时再加独立 bundle，而不是复制 `main.ts`。
- `live-ops` 与 `voice-agent` 现在是可运行 preset，但边界是“会话内场控/语音入口”：`liveops` 用普通消息模拟弹幕参与和场控关键词，不接直播平台事件；`voice` 只把音频附件当元数据提示，不内置 ASR、不拨打电话，音频回复只发送项目内文件或已授权 URL。

### 5.1 生成链路

1. `project_create` 收到 `preset`，校验它在 `PRESET_IDS` 中，且不能同时给 `template`。
2. `scaffold_preset` 读取 `templates/presets/<id>.json` 与 `templates/bundles/<id>.json`，校验基础模板、功能包 id、`always` 子集。
3. 生成 `hbot.json`：基础模板能力 + preset 能力并集（`state.kv` / `state.history` / `ai` / `group.*` 等），写入人设。
4. 生成 `src/main.ts`：显式 import bundle 内功能包，`ROUTED` 按 `ctx.command.featureId` 分发，`ALWAYS` 只放无命令包。
5. 复制选中功能包的 `feature.json` + `index.ts`，写 `preset.json` 与 preset 版 `AGENTS.md`。
6. 继续走原有 `dts::write_host_dts`、`bots.json`、落库、切 workspace；失败按 `ScaffoldReport.files` 回滚。

### 5.2 暂不做

- 不做真实电话外呼、内置 ASR/TTS、直播平台事件接入：`voice-agent` 只做语音工单/回拨和音频回复，`live-ops` 只做会话内场控；需要真实语音/直播链路时先补适配器。
- 不做自动发帖、外部 CRM 同步、招聘网站同步：`content-creator` / `crm-desk` / `recruiting-desk` 都只维护本地台账，平台动作由用户显式执行。
- 不做支付、退款的实际资金动作；电商做本地商品/订单台账，不接支付和真实物流，退款仍转人工。
- 不做 NSFW、涩图、骂人、打劫、任意代码执行；与 `docs/28` 的“不做”清单一致。
- 不把 `community` 的 88 个包继续塞进每个 preset；需要全量示例时仍可直接选 `community` 架构模板。
- 不默认开启踢人/禁言；需要时先补平台适配器冒烟，再显式授权。

## 6. 验收标准

每个 preset 至少满足：

1. 新建项目时能选到该 preset，生成后项目可启动。
2. `hbot check` 通过；`hbot.json` 能力声明等于基础模板 + bundle 的并集，没有多授。
3. `feature.json` 命令全项目唯一、每条 ≤32 字符、不含空白；功能包总数 ≤128。
4. 默认启用包数量控制在 8–12 个；其余包在目录里可见但默认关闭。
5. `/帮助` 只列出已启用功能；关闭的功能不响应。
6. 至少一条真实平台入站/出站冒烟（QQ 官方或 mock），群管动作只在适配器支持的平台验证。
7. 项目 README / `AGENTS.md` 写清：这个 Bot 适合什么、默认开了什么、怎么加/减功能包、哪些平台没验证。
8. Web 新建对话框显示 preset 名称与摘要；与 `preset.json` 同源。
9. Rust `cargo test -p hbot-code`、RPC 建项测试、前端 typecheck/test/build/预算全过。

当前已覆盖 1–5、8–9 的代码级验证；6–7 的真实平台冒烟按 preset 的目标平台逐项补，`verifiedPlatforms` 暂为空。

## 7. 后续

1. 用真实 QQ 官方 / OneBot / Telegram / Feishu 各跑一条入站/出站，把结果填进各 preset 的 `verifiedPlatforms`。
2. 企业审批 preset 已作为 `workflow-approval` 落地；下一步是补真实飞书/企微审批 API 或外部工单系统插件，而不是继续加本地命令。
3. 把 `community` 的 88 包按 `community-core` / `community-fun` 继续拆目录时，保留 `community` 全量模板作为兼容入口。
4. 若要给 Web 工坊加 preset 卡片，直接读 `templates/presets/*.json` 生成，不再手写第二份文案。
5. 运行时与语言分层（手机 TS/QuickJS、桌面普通 Bot TS/QuickJS、游戏自动化 Rust/Go 原生）见 [30-bot-tech-stack.md](30-bot-tech-stack.md)；preset 只选玩法，不在这里重复写技术栈。

## 8. 参考

- Discord Bot 目录分类：https://discordbots.net/?category=moderation
- Discord 游戏社区 Bot：https://www.discords.ai/wiki/best-gaming-discord-bots-2025
- VoidBots 目录：https://voidbots.net/?ref=bestwebsiterank
- Discord 音乐 Bot：https://discordforge.org/blog/top-3-music-bots-2025
- Telegram HotBots：https://hotbots.online/
- Telegram TGFind：https://tgfind.app/
- Telegram Nidium 分类：https://nidium.com/en/categories
- Telegram Utilities 示例：https://toptonapp.com/categories/utilities/?adverts_sort=random-asc&display=list&pg=2
- Telegram AI 分类：https://toptonapp.com/categories/ai/?adverts_sort=date-desc&pg=50
- QQ 频道打卡机器人：https://qun.qq.com/qunpro/robot/share?robot_appid=102047321
- QQ 智能体小 Q：https://qun.qq.com/qunpro/robot/agent-index
- Yunzai 插件索引：https://gitee.com/FanSky_Qs/Yunzai-Bot-plugins-index
- Yunzai 插件索引（NyaOH）：https://gitee.com/NyaOH/Yunzai-Bot-plugins-index
- Yunzai 插件索引（liu_guang_qi）：https://gitee.com/liu_guang_qi/Yunzai-Bot-plugins-index
- Yunzai 大型插件：https://fcdocs.tianstudio.top/other/plugins.html
- YunzaiJS 模块配置：https://yunzaijs.github.io/docs/docs/b-next/user-docs/start/
- Slack Marketplace：https://slack.com/intl/en-gb/marketplace
- Slack App Directory：https://slack.com/apps?tp=pn287f
- Teams 应用能力：https://learn.microsoft.com/zh-cn/microsoftteams/apps-in-teams
- Teams Bot 类型：https://learn.microsoft.com/en-us/microsoftteams/platform/bots/overview
- Teams Live chat：https://learn.microsoft.com/nl-nl/microsoftteams/set-up-live-chat
- Zapier Chatbot 用例：https://zapier.com/blog/chatbot-use-cases/
- GPTBots 企业场景：https://www.gptbots.ai/blog/enterprise-chatbots
- SupportGPT Bot 类型：https://supportgpt.app/blog/types-of-chatbots
- Articsledge Chatbot 数据：https://www.articsledge.com/post/ai-chatbots
