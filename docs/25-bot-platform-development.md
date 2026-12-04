# 25. Bot 平台开发文档与 Skill

日期：2026-12-01

## 目的

把 QQ、飞书、Telegram、Discord、钉钉、企业微信、微信（公众号/服务号 + 微信客服）、抖音、OneBot 11、Webhook、local/custom 的平台文档集中到项目内，供人和 agent 共用。目标是让 agent 接新平台时先读对文档、按 HBot 契约落地，而不是凭记忆拼端点。

## 入口

- 总索引：`docs/bot-platform-docs/INDEX.md`
- QQ 全量快照：`docs/bot-platform-docs/qq/INDEX.md`
- QQ 端点：`docs/bot-platform-docs/qq/API-INDEX.md`
- QQ 事件：`docs/bot-platform-docs/qq/EVENT-INDEX.md`
- 其他平台官方文档：`docs/bot-platform-docs/official-docs/`
- 其他平台抓取报告：`docs/bot-platform-docs/OFFICIAL-DOCS-REPORT.md`
- 各平台接入说明：`docs/bot-platform-docs/platforms/`
- 开发界面 Agent 团队：`docs/bot-platform-docs/AGENTS.md`
- 已安装主 Skill：`C:\Users\MSUser\AppData\Local\Doubao\User Data\Default\.doubao\agent_mode\workspace\.user_skills\bot-platform-development\SKILL.md`

## 开发界面 Agent

`docs/bot-platform-docs/AGENTS.md` 列出 11 个可直接选择/安装的开发 Agent，每个都是独立 Skill 目录，自带对应平台 reference：

| Agent | 覆盖 |
|---|---|
| QQ 官方机器人开发 | `qq_official`，自带 423 页全量文档 |
| 飞书机器人开发 | `feishu`，自带 146 页官方专题文档 |
| Telegram 机器人开发 | `telegram`，自带 Bot API / Types / 入门 / FAQ 官方全文 |
| Discord 机器人开发 | `discord`，自带官方仓库 189 页 |
| 钉钉机器人开发 | `dingtalk`，自带 233 页官方专题文档 |
| 企业微信机器人开发 | `wecom`，自带 42 个核心页 + 986 页官方导航索引 |
| 微信机器人开发 | 公众号/服务号 + 微信客服，自带 45 页官方文档；HBot 未适配 |
| 抖音机器人开发 | IM 客服/私信，自带 15 页官方文档；HBot 未适配 |
| OneBot 11 机器人开发 | `onebot11`，自带官方规范 19 页 |
| Webhook / 本地 / 自定义 Bot | `webhook`、`local`、`custom` |
| Bot 接入验收 | 跨平台统一验收闸门 |

HBot 当前没有 Slack、个人微信、WhatsApp 适配器，也没有 `wechat_mp`、`wechat_kf`、`douyin` runtime adapter。微信/抖音 Agent 先交付协议与接入设计，不能把改 `bots.json` 说成能直接跑；微信只覆盖公众号/服务号与微信客服，不含个人微信。

## 覆盖范围

QQ 是官方 sitemap 的正文全量快照：424 个 URL，成功 423 个，唯一失败是官方 `404.html`。

其他平台是“能拿到的官方文档”的专题快照，不再只是端点摘要：

- 飞书：146 页，覆盖消息、群、事件回调、鉴权、API 调用；来源 `https://open.feishu.cn/llms.txt`。
- 钉钉：233 页，覆盖机器人、群/单聊、消息、卡片、事件；来源 `https://open.dingtalk.com/llms.txt`。
- 企业微信：42 个核心页全文，覆盖认证、回调、消息/事件格式、群聊、素材、智能机器人、客服；另有 986 页服务端 API 官方导航索引。
- Telegram：Bot API、Types、入门、FAQ 4 篇官方全文；来源 `https://core.telegram.org/bots/api.md`。
- Discord：官方仓库 `developers/` 189 页；来源 `https://github.com/discord/discord-api-docs`。
- OneBot 11：官方规范 19 页；来源 `https://github.com/botuniverse/onebot-11`。
- 微信：公众号/服务号 27 页 + 微信客服 18 页；公众号/服务号直取官方 Markdown，微信客服正文来自企业微信开发者中心 `docFetch/fetchCnt` 镜像。覆盖回调验签/AES、消息与事件、被动回复、客服消息、`sync_msg`/`send_msg`、欢迎语、素材、账号与错误码。
- 抖音：15 页；覆盖 IM 客服工作台、客服私信支付气泡、私信/进入会话/已读/撤回/主动授权事件、主动私信、存量企业号私信、`client_token` 与签名算法。

飞书/钉钉/企业微信不是全站镜像：它们按 Bot 接入主题筛选，避免把直播、会议、审批、通讯录等无关页面塞进 Agent。微信/抖音也只覆盖本轮能抓到的官方页，同样不是全站镜像。需要冷门页面时按各自 `INDEX.md` 或官方入口补抓。

## 更新

`bot-platform-development` Skill 的 `scripts/update-docs.ps1` 负责重抓 QQ 文档、重建索引，并同步到 `docs/bot-platform-docs/qq/`。

其他平台用项目脚本手动更新：

- `docs/bot-platform-docs/scripts/crawl-platform-docs.cjs`：飞书、钉钉、企业微信、Discord。
- `docs/bot-platform-docs/scripts/crawl-static-docs.ps1`：Telegram、OneBot 11。
- `docs/bot-platform-docs/scripts/crawl-wecom-core.py`：企业微信核心页 + 官方服务端 API 导航索引。
- 微信/抖音本轮为一次性抓取，尚未固化成仓库脚本；来源 URL 见 `official-docs/wechat-mp/INDEX.md`、`official-docs/wechat-kf/INDEX.md`、`official-docs/douyin/INDEX.md`。
- `node docs/bot-platform-docs/scripts/build-agents.cjs`：重新生成 11 个 Agent。

不做定时调度，手动执行；更新后必须检查页面数、索引行数、断链和 `last_updated` 变化，失败时保留旧快照并报告原因。

## 运行时群事件覆盖（2026-12-04）

平台文档是“协议知识”，不等于 runtime adapter 已实现。当前已接 OneBot 11、Telegram、飞书、QQ 官方、Discord 与通用 Webhook：

| 事件 | OneBot 11 | Telegram | 飞书 | Webhook | 其它 runtime adapter |
|---|---|---|---|---|---|
| 普通消息 | 已实现 | 已实现 | 已实现 | 已实现 | 企业微信 / 钉钉 / local |
| 入群 `member_joined` | 已实现（`notice.group_increase`） | 已实现（`message.new_chat_members`，按人拆条） | 已实现（`im.chat.member.user.added_v1`，按人拆条） | 显式 `eventType` | QQ 官方：已实现（`GROUP_MEMBER_ADD`，主动消息；需 `GROUP_MEMBER_EVENT`）；Discord：已实现（`GUILD_MEMBER_ADD`，需 `GUILD_MEMBERS`，会话映射系统频道） |
| 退群 `member_left` | 已实现（`notice.group_decrease`） | 已实现（`message.left_chat_member`） | 已实现（`im.chat.member.user.deleted_v1`） | 显式 `eventType` | QQ 官方：已实现（`GROUP_MEMBER_REMOVE`）；Discord：已实现（`GUILD_MEMBER_REMOVE`） |
| 入群申请 `join_request` | 已实现（`request.group`，附言进 `ctx.text`） | 已实现（`chat_join_request`，适配器已订阅） | 平台无此事件 | 显式 `eventType` | QQ 官方：已实现（`GROUP_JOIN_REQUEST`，机器人需是群管理员）；Discord 无此事件 |
| 戳一戳 `poked` | 已实现（`notice.notify.poke`） | 平台无此事件 | 平台无此事件 | 显式 `eventType` | 未接 |
| 撤回 `message_recalled` | 已实现（`notice.group_recall`） | 平台无独立撤回事件 | 已实现（`im.message.recalled_v1`） | 显式 `eventType` | QQ 官方无入站撤回事件（只有撤回 API）；Discord：已实现（`MESSAGE_DELETE` / `MESSAGE_DELETE_BULK`，`targetId` 是消息 ID） |

群事件复用消息入站管道，功能包在 `onMessage` 里用 `ctx.eventType` 分支；`ctx.actorId` / `ctx.targetId` / `ctx.operatorId` 带主体、目标和操作者。群事件是 **opt-in**：项目要在 `defineBot` 里写 `groupEvents: true`，否则 runtime 只投递普通消息（社区 preset 已经默认写 `true`）。接线前提：飞书应用后台要订阅“用户进群 / 用户退群 / 消息撤回”事件；Telegram 不需要额外开关，适配器已经在 `getUpdates` 订阅 `message` 与 `chat_join_request`；QQ 官方要在开放平台为机器人申请 `GROUP_MEMBER_EVENT`（`1 << 24`），运行时默认打开这一位，未授权时可用 `HBOT_QQ_GROUP_EVENTS=0` 关掉，否则网关会因多声明无权限 intent 断开；QQ 成员事件没有 `msg_id`，自动欢迎走主动消息，需要平台授予主动推送权限（无权限时平台返回 `40034105`，不会伪造成功）。Discord 要在开发者后台开启 `GUILD_MEMBERS` 特权 intent，否则 Gateway 会以 `4014` 关闭；成员事件没有 `channel_id`，适配器用 `GUILD_CREATE` 缓存的系统频道（缺失时取第一个文本频道）作为会话，缓存缺失时退回合成的 `guild:<guild_id>` 并在发送时向 REST 解析。飞书 v2 事件类型从 `header.event_type` 读取（兼容旧夹具的 `event.type`），一条成员事件带多个用户时按人拆成多条，机器人不处理的事件返回 200 + `ignored` 而不是 400，避免平台重投。通用 Webhook 的群事件只要带上 `eventType`，`text` 可为空，并可选 `targetId` / `operatorId`。

尚未做：其它平台的自动审批策略（QQ 官方已能通过 `ctx.group.listJoinRequests` 拉申请列表并精确 `approve_join` / `reject_join`，用 `ctx.group.listBlacklist` 分页查群黑名单，用 `ctx.group.listMembers` 分页查群成员，并用 `ctx.group.listJoinApprovalStrategies` / `createJoinApprovalStrategy` / `updateJoinApprovalStrategy` / `deleteJoinApprovalStrategy` / `executeJoinApprovalStrategy` / `updateJoinApprovalWhitelist` 管理机器人级策略；OneBot 仍只能把入站事件的 `requestId` / `requestSubType` 原样传回手动审批，没有策略接口；Telegram 只有按 chat + user 的审批，不认 `requestId`，且没有成员列表接口；飞书未接审批）、按关键词自动撤回、企业微信/钉钉成员变更（平台机器人回调本身没有成员事件，只能走通用 Webhook 桥接）、微信/抖音 native adapter。不要因为平台文档里写了某个事件，就在项目里假设 runtime 已经会推。
