# 10 · 插件模型：seam + 槽位

> 一个能力是怎么被"装进去"的，以及为什么本项目刻意不做运行时动态插件。

## 1. 两种"插件"要分开谈

| 形态 | 谁在用 | 本项目的选择 |
|---|---|---|
| **编译期插件**（一个能力 = 一个 crate / 一个端口 trait + 一个实现） | HBot-Next | ✅ 全部能力都这么接 |
| **运行时插件**（dlopen / 动态加载 / 用户脚本注册新的宿主能力） | 某些编辑器与 agent 宿主 | ❌ 明确不做，见 §5 |

所以本文说的"插件"，指的是**编译期可替换的端口实现**，不是"用户能装的扩展包"。

## 2. 三个层次的 seam

### 2.1 domain 层：`hbot-core::ports` 的 5 个端口

| trait | 谁实现 | 为什么需要它 |
|---|---|---|
| `Clock` | `SystemClock`（core 自带）；测试用固定时钟 | 领域层不直接读系统时间，重放与定时才能确定 |
| `IdGenerator` | `UuidIds`（rpc）；测试用计数替身 | 每个实体一个方法，避免"任意 UUID 塞进任意字段" |
| `CommandRunner` | `hbot-command` | 换隔离实现（Job Object → 受限令牌 → cgroup/Landlock）不动调用方 |
| `EventSink<E>` | `hbot-rpc` 的 `WsServer::event_sink()`、桌面事件泵、`hbot serve` 的 `forward_events` | 泛型在负载类型上，core 不认识 UI `Event` |
| `BotState` / `HistoryReader` | `StoreBotState`（rpc） | `ctx.kv` / `ctx.history` 的后端 |

### 2.2 runtime 层：每个能力的"槽位"

`hbot-code` 里每个能力都是同一个形状（`AGENTS.md` §8 第 4 步）：

```text
清单声明（hbot.json capabilities.*）
        │  每次重读，不缓存
        ▼
  SendSlot / StateSlot / AiSlot / JobSlot / WaitSlot / FileSlot / SqlSlot / DeviceSlot
        │  ① 参数闸（core 的 validate_*）
        │  ② 声明闸（HBOT_*_NOT_DECLARED）
        │  ③ 装配闸（HBOT_*_UNAVAILABLE）
        ▼
  端口 trait：SendQueue / BotState / AiClient / JobQueue / WaitQueue / FileBackend / SqlBackend / DeviceBackend
        │
        ▼
  hbot-rpc 的实现（StoreSendQueue / StoreBotState / ProviderAiClient / StoreJobQueue / StoreWaitQueue / ProjectFiles / StoreSqlBackend / DeviceGate+WindowsBackend）
```

两道闸分开报码是刻意的：`NOT_DECLARED` 要用户去改 `hbot.json`，`UNAVAILABLE` 要用户去 IDE 设置里配宿主（`AGENTS.md` 坑 59）。

### 2.3 platform 层：适配器

`hbot-bot::BotAdapter` 是平台 seam：`subscribe` / `send` / `stop`。实现有四个：
`OneBotAdapter`（WS）、`QqAdapter`（官方 HTTP）、`LocalAdapter`（不联网，回复写进 run log）、以及测试里的假适配器（`TestAdapter` / `ClosableAdapter`）。
换平台不改 supervisor / 队列 / outbox 一行 —— 这是 `crates/hbot-adapters` 存在的全部理由。

## 3. 组合根在哪

**只有一处**：`crates/hbot-rpc/src/app/mod.rs` 的 `AppState::open` / `start_bot`。
桌面（`hbot-desktop`）与无头（`hbot-cli serve`）都调同一个 `AppState`，所以"桌面能做的事后台做不了"这种分叉在本项目里不存在，
也**不允许**新加第二个组合根（`AGENTS.md` §0.3 / §9）。

新增能力的接线清单（历史上一共踩过 5 次同名坑，见 `AGENTS.md` 坑 66）：

1. `SandboxHandlerConfig` 加字段；
2. `SandboxHandler::new` 从 `config` 取（写 `None` 会静默丢掉整个能力）；
3. `worker()` 里调 `sandbox.set_*`；
4. `start_bot` 的结构体字面量；
5. `crates/hbot-parity/tests/support/mod.rs` 的字面量（否则 `--all-targets` 编译红）。

## 4. 与 DSH（Cordis）的对照

| 维度 | DSH / Cordis | HBot-Next |
|---|---|---|
| 能力单元 | 一个包（目录），带 `README.md` 与 `cordis.patch.yml` | 一个 crate（目录），带 `README.md`（本仓已补齐 17 份） |
| 组合方式 | 运行时服务名 `ctx.subagents` + Cordis 依赖注入 | 编译期端口 trait + 显式构造注入（`Arc<dyn Trait>`） |
| 声明依赖 | `package.json` 的 `peerDependencies` | `Cargo.toml` 的 path 依赖 + `cargo run -p xtask -- deps` 的方向检查 |
| 加载 | 运行时按配置加载插件 | 链接期静态装配，组合根只有 `AppState` 一处 |
| 用户扩展 | 可装第三方插件 | 改代码 / 加 crate（**无**第三方运行时扩展） |

两者要解决的问题不同：DSH 要"同一个内核配不同的能力组合"，本项目要"同一个产品在三种宿主上行为一致且可审计"。
后者一旦允许运行时加载任意代码，`capabilities` 三层判据（声明 / 设置 / 限时会话）就全部失去意义。

## 5. 为什么不做运行时动态插件

> 2026-11-27 补充：项目已有**声明式运行时插件 v1**（`.hbot/plugins/<id>/plugin.json`，
> 工具可用 `command` / `http` / 显式 `node` 传输），见
> [`docs/16`](16-runtime-plugins-process-and-deploy.md)。`node` 传输由宿主通过
> `CommandRunner` 启动**用户环境里的外部 node**，宿主本身不链接 Node、不捆绑
> `node_modules`；没有声明 `node` 的插件不需要 Node。下表约束的是 **dlopen / 把任意 JS
> 加载进宿主 / 自定义 Agent 循环** 这类动态插件，仍然明确不做。

| 相冲突的不变量 | 说明 |
|---|---|
| 宿主不依赖 Node（`AGENTS.md` §0.1） | 动态插件不能把 Node/V8 塞进宿主；`node` 插件只能经显式清单 + `.hbot/agent.json` 的 `pluginNode` 启动外部进程，且不是沙箱；`pluginNode` 不等于放开 `run_command` |
| 只有一个 Agent 循环（§0.3） | 允许插件注册"另一个 Agent 循环"等于把这条规则废掉 |
| 只有一份契约（§0.4） | 插件会带来第二套 Command/Event，TS 生成物与 UI 立刻分裂 |
| 安全边界 fail-closed（§4.4） | dlopen 的代码不受 `hbot-command` 的隔离约束，也没法审计 |

如果确实需要"用户自己加行为"，正确的位置是**机器人项目里的 TypeScript**（`src/main.ts` 的 handler），不是宿主插件。

### 5.1 功能包不是第二套插件运行时

后续要落地的「功能包」（`src/features/<id>/feature.json` + `index.ts`）仍然属于**项目 TypeScript**：它在构建期被项目入口 import、跟着项目一起编译进同一个 isolate，不新增宿主加载器、不注册第二套事件总线。

- **基础能力进宿主**：平台动作（如 `ctx.group.perform`）、权限、会话策略、限流、调度、存储、审计、AI 预算由 Rust 核心提供，经 `hbot.json` 能力声明逐项授权。
- **具体玩法进项目**：签到、抽卡、点歌、关键词回复这类没有平台协议逻辑的功能，写成项目内模块；功能包 manifest 只描述命令、默认开关和所需能力，不携带可执行宿主插件。
- **模板是可复制示例**：`system` 功能包是给人看、给人改的样板，不是宿主内置行为。
- **不做**：宿主运行时扫描并动态 import 任意 JS、`onMessage` 插件、把 109 个 ZeroBot 功能塞进 Rust 核心。

边界与启动链的落地顺序见 `docs/27` §17 与后续 P0 记录。

### 5.2 功能包落地契约（2026-12-01）

**目录与清单。** 一个功能包是 `src/features/<id>/`，至少两份文件：

```text
src/features/checkin/
  feature.json   # 元数据；宿主扫描、校验、路由、限流都读它
  index.ts       # 玩法；由 src/main.ts 显式 import
```

`feature.json` 的字段（`serde(deny_unknown_fields)`，拼错直接编译失败）：

```json
{
  "id": "checkin",
  "name": "每日签到",
  "description": "每天签到领积分",
  "defaultEnabled": true,
  "commands": ["签到", "checkin", "我的", "me"],
  "capabilities": ["state.kv"],
  "rateLimit": { "perMinute": 60, "perUserPerMinute": 6 }
}
```

- `id` 必须等于目录名，`[a-z0-9_-]`，字母或数字开头，最长 64 字节；
- 一个项目最多 128 个功能包；`commands` 最多 32 条，每条不超过 32 字符、不能含空白；
  清单里写**不带 `/`** 的命令名（`"签到"`），匹配时 `签到` 与 `/签到` 都算命中；
- 命令**全项目唯一**：两个功能包声明同一个命令是编译错误，宿主不猜该给谁；
- `capabilities` 只是声明“用到了什么”，不构成授权；真正的权限仍在 `hbot.json`；
- `rateLimit` 是宿主级滑动一分钟限流，`0` = 不限；上限见
  `MAX_RATE_PER_MINUTE` / `MAX_RATE_PER_USER_PER_MINUTE`。

**宿主做什么。**

1. `FeatureRegistry::load(root)` 扫描并校验全部清单；坏清单是 `HBOT_FEATURE_INVALID`，
   不静默跳过。`src/features` 不存在 = 空集合，旧项目不受影响。
2. 每条消息按“本会话覆盖 > Bot 默认 > 清单默认值”合成 `FeatureState[]`，放进事件 JSON 的
   `features`；JS 侧 `ctx.feature` 只读这份快照。开关与配置走同一顺序。
3. 宿主按已启用功能包的 `commands` 匹配消息首词（允许一个 `/` 前缀，去掉开头的
   `@机器人`），命中后写入 `ctx.command = { featureId, name, args, raw }`。
   未命中或功能被关掉时没有 `ctx.command`。
4. 命中命令且清单配了 `rateLimit` 时，先经过 `FeatureRateLimiter`；超限直接回
   “操作太频繁，请稍后再试。”，**不进入功能包**、不消耗 AI 预算。
5. 功能状态分两层存：`bot_features` 存本会话覆盖，主键
   `(bot_id, conversation_id, feature_id)`；`bot_feature_defaults` 存当前 Bot 的默认层，
   主键 `(bot_id, feature_id)`，同一 Bot 的所有会话共享。没有会话行时用 Bot 默认，
   Bot 也没有行时才用清单 `defaultEnabled`，配置为 `{}`。存储层不解析 JSON、不校验 id
   是否还在清单里；清单删掉后的孤儿行会被读侧忽略。

**JS 面。**

```ts
// 每个功能包默认导出这个形状；宿主不动态加载它，src/main.ts 显式 import。
export interface FeatureModule {
  readonly id: string;
  onMessage(ctx: MessageCtx): void | Promise<void>;
}

ctx.command?: { featureId: string; name: string; args: string; raw: string };
ctx.feature.enabled(id): boolean;     // 未知 id 抛 HBOT_FEATURE_UNKNOWN
ctx.feature.config(id): unknown;      // 没有配置返回 {}
ctx.feature.list(): FeatureInfo[];    // 清单 + 本会话 / Bot / 清单三层合成
```

**RPC / UI。** `project_features` 不依赖会话，只读当前项目 `src/features/*/feature.json`，
返回 `ProjectFeatureView[]`；`bot_features { botId, conversationId }` 返回会话语义
`FeatureView[]`（含 `botEnabled` / `botUpdatedAt` 两个 Bot 默认层字段）；
`bot_feature_set { botId, conversationId, featureId, enabled, config }` 写会话覆盖；
`bot_feature_reset { botId, conversationId, featureId }` 删除会话覆盖、回落到 Bot 默认，
覆盖不存在时幂等成功。

Bot 默认层由 `bot_feature_defaults { botId }` 读、`bot_feature_default_set` 写、
`bot_feature_default_reset` 删。写接口的 `config: null` 表示保留原配置；会话层没有
覆盖行时，从 Bot 默认配置播种，避免只切开关丢掉 Bot 配置，Bot 也没有配置时写 `{}`；
传对象则整体覆盖，非对象直接拒绝。删除 Bot 默认后，没有会话覆盖的会话回到清单
`defaultEnabled` / `{}`。

Web 的「能力 → 项目功能包」是项目级只读目录：显示 88 个功能包、默认启用数、命令、
依赖能力和 `src/features/<id>/index.ts` / `feature.json` 路径。「能力 → Bot 默认」编辑
当前 Bot 的默认开关与配置，跨会话共享、不影响清单和其他 Bot。会话页的「本会话覆盖」只列
`updatedAt !== null` 的行，其余按 `botUpdatedAt` 分成「跟随 Bot 默认（N 个）」与
「跟随清单默认（N 个）」；每个覆盖可恢复默认，每个继承项可改为覆盖。项目功能包定义
由所有会话共用，**不要把它当成会话私有插件**。Agent 侧的 `bot_features` /
`bot_feature_set` 复用同一对 handler，不另造读写路径。

**模板。** `community` 模板带八十八个可复制示例：`system`（帮助/功能列表）、
`checkin`（签到、连续天数与会话配置）、`rules`（纯文本命令）、`guard`（无命令、默认沉默，可配置风控词）、
`keyword`（关键词自动回复）、`dice`（掷骰）、`draw`（抽卡/十连）、`rank`（积分排行 + 财富榜）、
`poll`（投票）、`quote`（随机语录）、`pick`（帮我选）、`translate`（默认关闭，走 `ctx.ai`）、
`guess`（猜数字）、`fortune`（今日运势）、`weather`（默认关闭，走 `ctx.http`，需允许 `wttr.in`）、
`music`（默认关闭，点歌检索，需允许 `music.163.com`）、
`rss`（默认关闭，读取 RSS/Atom，需允许目标站点）、
`tarot`（塔罗牌文本，不联网）、`poker`（抽扑克，不联网）、
`wordle`（5 字母猜单词，KV 状态）、`chatcount`（最近 50 条发言统计、参与人数与活跃跨度，只读历史）、
`sleep_manage`（晚安/早安睡眠记录，显示最近 7 次平均）、`drift_bottle`（文本漂流瓶）、
`handou`（猜成语，KV 状态）、`joke`（本地笑话）、`omikuji`（本地签文）、
`chrev`（文字反转）、`word_count`（最近 50 条热词）、`dish`（家常菜谱）、
`reborn`（随机投胎）、`cpstory`（双人短打）、`chouxianghua`（固定词替换）、
`breakrepeat`（打断复读）、`thesaurus`（多回复词库，默认关闭）、
`kfccrazythursday`（疯狂星期四）、`tiangou`（自嘲日记）、
`crypter`（可逆文本变换）、`drawlots`（多支抽签）、`emozi`（颜文字映射）、
`emojimix`（两个 emoji 合成 Emoji Kitchen 图片，默认关闭，走远程图片出站）、
`tracemoe`（动漫截图搜番，读公开 trace.moe 接口并尽力发预览图；默认关闭）、
`mcfish`（钓鱼/鱼篓/卖鱼）、`nihongo`（日语语法速查）、
`wallet`（积分与鱼币只读汇总）、`hyaku`（百人一首选译）、
`book_review`（公版书摘短评）、`b14` / `base64gua` / `baseamasiro`（三种自有文本编码）、
`hitokoto`（本地短句）、`nbnhhsh`（本地缩写词表）、`vtb_quotation`（原创主播口吻）、
`bilibiliparse`（B 站视频解析，默认关闭）、`github`（GitHub 仓库搜索，默认关闭）、
`warframeapi`（Warframe 世界状态，默认关闭）、`bilibili`（B 站用户卡/视频信息，默认关闭）、
`steam`（Steam 商店搜索，默认关闭）、`ygocdb` / `ygotrade`（游戏王卡查/卡价，默认关闭）、
`minecraftobserver`（Minecraft 服务器状态，默认关闭）、`movies`（猫眼电影列表，默认关闭）、
`bilicover`（B 站视频封面，走 `ctx.sendImage` 的远程图片路径；默认关闭，需要 `capabilities.send`）、
`ymgal`（月幕 Galgame 公开档案；OAuth 凭据从会话配置读取，只有非限制级条目才发封面）、
`kokomi`（原神玩家公开资料；只读 Enka.Network 名片/成就/深渊摘要，不渲染完整面板图）、
`wtf`（今日签）、`novel`（公版小说开头）、`pig`（ASCII 猪猪）、`event`（会话级事件提醒）、
`font`（占位文字图）、`gif`（随机猫 GIF）、`midicreate`（本地 MIDI + 二进制写盘）、
`ahsai` / `alipayvoice` / `jptingroom`（TTS + 语音出站）、`airecord`（AI 短回复 + TTS）、
`hs`（炉石卡牌搜索）、`guessmusic`（iTunes 试听猜歌）、`animetrace`（POST 识图）、
`danbooru`（nekos.best SFW 随机图）、`jandan`（煎蛋公开原图）、`saucenao`（SauceNAO 搜图）、
`bilibilipush`（B 站动态，需 Cookie）、`wantquotes`（据意查句，需 token）、
`shindan`（可配置端点 + 本地兜底）、`qzone`（自备 feed）、`baiduaudit`（百度文本审核，需密钥）、
`realcugan`（自建超分端点）、`aiimage`（Pollinations 公开图片 URL）。
它们不是宿主内置行为，删掉目录就等于删掉玩法。

## 6. 想加一个新能力，按这个顺序

1. `hbot-core` 定义规则与参数闸（唯一一份，带单测）；
2. `hbot-code` 的 `Capabilities` 加字段 + 槽位 + JS 桥 + `dts.rs`；
3. `hbot-rpc` 实现端口并接进 `start_bot`；
4. 端到端测试四件：`NOT_DECLARED` / `UNAVAILABLE` / 参数非法 / 跨 bot 隔离；
5. 文档：`docs/07-bot-runtime-blueprint.md` 的能力表与本节 §3 的清单。
