---
name: bot-platform-development
description: 为 HBot 开发、接入、调试和验收平台机器人时使用，优先覆盖 QQ 官方机器人（qq_official），也覆盖飞书、Telegram、Discord、钉钉、企业微信、OneBot 11、Webhook、local 与 custom。包含 QQ 官方文档本地全量快照（423 页）、54 个 API 端点索引和 22 个事件索引，以及飞书 146 页、钉钉 233 页、Telegram 4 篇、Discord 189 页、企业微信 42 个核心页 + 986 页导航、OneBot 11 19 页、微信 45 页（公众号/服务号 + 微信客服）、抖音 15 页官方文档快照，和各平台鉴权、事件/消息模型、发送端点、指令面板/自定义菜单、hbot.json/bots.json 字段、handler 约束、真实凭据验收和常见错误。微信与抖音目前只有开发 Agent 和官方协议，HBot 尚无 wechat_mp/wechat_kf/douyin adapter。用户说“开发 QQ 机器人”“接入飞书/Telegram/Discord/钉钉/企业微信 bot”“接入公众号/微信客服/抖音私信”“QQ 指令面板/底部菜单不生效”“机器人收不到消息/发不出去/回复重复”时使用。
---

# 机器人平台开发

这个 Skill 把「平台官方文档」和「HBot 当前真实实现」放在一起。平台协议以官方文档为准；字段名、连接方式、已实现能力、报错边界以仓库代码和 `hbot check` 为准。两者冲突时不要猜，记录日期并按真实运行结果修正。

QQ 官方文档是官方 sitemap 全量本地快照；飞书（146 页）、钉钉（233 页）、Telegram（4 篇）、Discord（189 页）、企业微信（42 个核心页 + 986 页官方导航）、OneBot 11（19 页）也已有官方文档快照。微信（公众号/服务号 27 页 + 微信客服 18 页）和抖音（15 页）也已有官方文档快照，但只覆盖当前能抓到的页面，不是全站镜像；HBot 也还没有对应 runtime adapter。飞书/钉钉/企业微信是“HBot 接入主题”的专题快照，不是全站镜像；Telegram/OneBot/Discord 是官方文档或官方仓库对应范围的全量。不要把摘要说成全文，也不要把专题快照说成全站镜像。

在 HBot 仓库内工作时，项目内镜像在 `docs/bot-platform-docs/`；先读 `docs/bot-platform-docs/INDEX.md`，再按平台进入。Skill 里的 `references/` 是安装后的自包含副本，两份内容应保持一致。

## 平台 Agent（开发界面可直接选）

如果开发界面已加载对应 Agent，单一平台任务优先选它；跨平台或不确定平台时留在本 Skill：

| Agent | 平台 |
|---|---|
| `hbot-qq-official` | QQ 官方机器人，自带 423 页全量文档 |
| `hbot-feishu` | 飞书 / Lark，自带 146 页官方文档 |
| `hbot-telegram` | Telegram，自带 Bot API / Types / 入门 / FAQ 官方全文 |
| `hbot-discord` | Discord，自带官方仓库 189 页 |
| `hbot-dingtalk` | 钉钉，自带 233 页官方文档 |
| `hbot-wecom` | 企业微信，自带 42 个核心页 + 986 页官方导航 |
| `hbot-wechat` | 公众号/服务号 + 微信客服，自带 45 页官方文档（HBot 未适配） |
| `hbot-douyin` | 抖音 IM 客服/私信，自带 15 页官方文档（HBot 未适配） |
| `hbot-onebot11` | OneBot 11，自带官方规范 19 页 |
| `hbot-local-custom` | Webhook / local / custom |
| `hbot-bot-acceptance` | 跨平台接入验收 |

这些 Agent 与主 Skill 共用同一套 `references/` 口径；平台范围仍以本文件的“平台矩阵”为准。

## 30 秒判断

| 用户要什么 | 先读 | 先做什么 |
|---|---|---|
| 新接一个平台 | 本文件“平台矩阵”+ 对应 `references/<platform>.md` | 确认入站方式、`bots.json` 必填字段、出站端点，再建项目 |
| 开发 QQ 单聊/群聊 | `references/qq-official.md`；端点查 `references/qq-docs/API-INDEX.md` | 先跑通 `GET /gateway` + 文本被动回复，再谈面板/菜单 |
| 改 QQ `/` 面板或底部菜单 | `references/qq-official.md` §7/§8 | 先 GET 备份；面板和菜单两套都改；客户端重进验证 |
| QQ 收不到/发不出/回复重复 | `references/qq-official.md` 常见错误 + §4/§5 | 先看事件名、`mentions[].is_you`、`msg_id`/`msg_seq`，不要先改代码 |
| 发图片/文件 | 对应平台 reference 的附件段 | 先确认平台有接口、HBot 适配器是否已实现；不要假设 `reply()` 能带附件 |
| 飞书/钉钉/企业微信回调不通 | 对应 reference 的“URL 验证/签名/解密”段 | 先用 loopback 验证 challenge/签名/解密，再上真实回调 |
| 接公众号/服务号 | `references/wechat-mp.md` | 先分清公众号客服消息与微信客服；HBot 未适配，先交付协议/设计 |
| 接微信客服 | `references/wechat-kf.md` | 先验证企微回调 + `kf_msg_or_event` + `sync_msg` 游标；HBot 未适配 |
| 接抖音私信/客服 | `references/douyin.md` | 先分清 IM 客服、客服私信、存量企业号私信、主动私信；不要承诺通用文本 API |
| Telegram 重复/丢更新 | `references/telegram.md` §2 | 检查 `offset` 是否只在成功后推进 |
| OneBot 回复引用错 | `references/onebot11.md` | 确认 `message_id` 是平台真 id，不是合成兜底 id |
| 不知道选官方 QQ 还是 OneBot | 本文件“怎么选平台” | 官方合规但群聊默认只给 @；OneBot 能读全群但依赖非官方实现 |

拿不准时先读 `references/hbot-project-contract.md`，不要先猜目录和字段。

## 先读哪份参考

| 目标 | 必读 |
|---|---|
| 任何平台的项目结构、manifest、handler、验收 | `references/hbot-project-contract.md` |
| QQ 官方机器人、QQ 群/单聊、指令面板、底部菜单 | `references/qq-official.md`；端点查 `references/qq-docs/API-INDEX.md`，事件查 `references/qq-docs/EVENT-INDEX.md`，全文查 `references/qq-docs/INDEX.md` |
| QQ 官方文档逐页原文 | `references/qq-docs/pages/`（423 个页面，带 source / last_updated） |
| 飞书事件回调、tenant token、图片/文件 | `references/feishu.md`；全文查 `references/feishu-docs/INDEX.md` |
| Telegram long-poll、sendMessage、附件 | `references/telegram.md`；全文查 `references/telegram-docs/INDEX.md` |
| Discord Gateway、消息与附件 | `references/discord.md`；全文查 `references/discord-docs/INDEX.md` |
| 钉钉 Stream、单聊 senderStaffId、sessionWebhook | `references/dingtalk.md`；全文查 `references/dingtalk-docs/INDEX.md` |
| 企业微信 AES 回调、应用消息、media/upload | `references/wecom.md`；全文查 `references/wecom-docs/INDEX.md`，全量导航查 `OFFICIAL-INDEX.md` |
| 公众号/服务号 XML 回调、安全模式、客服消息 | `references/wechat-mp.md`；全文查 `references/wechat-mp-docs/INDEX.md` |
| 微信客服回调、sync_msg、send_msg | `references/wechat-kf.md`；全文查 `references/wechat-kf-docs/INDEX.md` |
| 抖音 IM 客服、客服私信、私信事件、存量企业号私信 | `references/douyin.md`；全文查 `references/douyin-docs/INDEX.md` |
| OneBot 11 正向 WS、事件、动作、附件 | `references/onebot11.md`；全文查 `references/onebot11-docs/INDEX.md` |
| 通用 HTTP Webhook（HBot 自有协议） | `references/webhook.md` |
| 本地试跑与 custom 外部进程 | `references/local-custom.md` |

### QQ 文档完整性

QQ 官方文档不再只给摘要：

- `references/qq-docs/INDEX.md`：官方 sitemap 的 423 个页面总索引，按章节分组，保留本地文件、官方 URL、官方“上次更新”。
- `references/qq-docs/API-INDEX.md`：54 个 API 端点，方法、路径、用途、频率限制、本地全文、官方原文。
- `references/qq-docs/EVENT-INDEX.md`：22 个事件页，本地全文与官方原文。
- `references/qq-docs/pages/`：每个页面的正文快照；先看索引，再按需读单页，不要一次把 423 页全读进上下文。

官方文档有 `autogen` 接口页、`server-inter` 场景页、Python/Go SDK 页三种视图，同一能力可能在三处出现；以 `autogen` 的字段表和 `server-inter` 的限制说明为准，SDK 页只作调用示例。页内“请求/响应/错误码”tab 若是运行时渲染，快照可能只保留静态正文，关键字段回官方原文复核。

## 平台矩阵

| `bots.json.platform` | 入站 | 出站 | 必填连接字段 | HBot 适配器 |
|---|---|---|---|---|
| `qq_official` | QQ 网关 WebSocket；单聊/群 @ | QQ OpenAPI 被动回复 | `appId`、`clientSecret` | `platforms/qq` |
| `feishu` | HTTP 事件回调（明文/Encrypt Key） | 飞书 IM API | `appId`、`clientSecret`、`token`、`port` | `platforms/feishu` |
| `telegram` | `getUpdates` long-poll | Bot API `sendMessage` / `sendPhoto` / `sendDocument` | `token` | `platforms/telegram` |
| `discord` | Gateway v10 WebSocket | `POST /channels/{id}/messages` | `appId`、`token` | `platforms/discord` |
| `dingtalk` | Stream 模式 WebSocket | 单聊 `oToMessages/batchSend`、群 `groupMessages/send`、`sessionWebhook` | `appId`、`clientSecret` | `platforms/dingtalk` |
| `wecom` | HTTP 加密 XML 回调 | 应用消息 `message/send`、`media/upload` | `appId`、`clientSecret`、`token`、`agentId`、`encryptKey`、`port` | `platforms/wecom` |
| `onebot11` | 正向 WebSocket 事件 | `send_private_msg` / `send_group_msg` | `url`；可选 `token` | `platforms/onebot` |
| `webhook` | 本机 HTTP + HMAC | POST `url` + HMAC | `token`、`port` | `platforms/webhook` |
| `local` | 只能 `bot_inject` | 只写 run log，不真发 | 无 | `platforms/local` |
| `custom` | 外部进程自己的协议 | 外部进程自己的协议 | `customBot` | `runtime/custom` |

### 有 Agent/文档、但 HBot 尚未适配的平台

| 平台 | Agent | 官方文档 | 当前能力 | 边界 |
|---|---|---|---|---|
| 微信公众号/服务号（`wechat_mp`） | `hbot-wechat` | 27 页 | 协议、回调、客服消息、菜单、素材 | 无 adapter；不能改 `bots.json` 直接跑 |
| 微信客服（`wechat_kf`） | `hbot-wechat` | 18 页 | 企微回调、`sync_msg`、`send_msg`、欢迎语 | 无 adapter；token 用微信客服 Secret |
| 抖音（`douyin`） | `hbot-douyin` | 15 页 | IM 客服、客服私信、私信事件、存量企业号私信 | 无 adapter；通用文本私信不成立 |

这三行不是 `bots.json.platform` 的合法值；`PLATFORMS` 里没有 `wechat_mp`、`wechat_kf`、`douyin`。需要真实运行时，先新增适配器与路由，再谈连接字段。

平台清单的唯一来源是 `crates/hbot-rpc/src/app/runtime/mod.rs` 的 `PLATFORMS`；新增平台要同时改这里和 `PlatformRouter` 的 `match`，否则 `bots.json` 校验或路由会露馅。

当前仓库没有 Slack、个人微信、WhatsApp 适配器；不要把它们写成“已支持”。微信只做到公众号/服务号 + 微信客服，不含个人微信。需要这些平台时，先按 `custom` 或新增适配器评估，不要假装 `bots.json` 填个字段就能跑。

## 怎么选平台

| 需求 | 选 |
|---|---|
| QQ 官方机器人、单聊、群 @、频道 | `qq_official` |
| QQ 全群消息、个人号、NapCat/LLOneBot/Lagrange | `onebot11` |
| 飞书企业自建应用、事件回调 | `feishu` |
| 钉钉企业内部机器人、Stream | `dingtalk` |
| 企业微信自建应用、加密回调 | `wecom` |
| Telegram Bot | `telegram` |
| Discord Bot | `discord` |
| 自建系统/工单/爬虫推送 | `webhook` |
| 先本地把 handler 跑通 | `local` |
| 私有协议、任意平台 SDK、常驻 Node 进程 | `custom` |
| 公众号/服务号客服消息、菜单、素材 | 协议/设计用 `wechat-mp.md`；HBot 未适配 |
| 微信客服接待、`sync_msg`、欢迎语 | 协议/设计用 `wechat-kf.md`；HBot 未适配 |
| 抖音 IM 客服、客服私信、存量企业号私信 | 协议/设计用 `douyin.md`；HBot 未适配 |

QQ 官方和 OneBot 不是二选一：官方合规、可上架，但群聊默认只给 @ 消息；平台有富媒体上传 API，HBot 的 QQ 适配器已接群/单聊出站附件、频道图片与入站附件元数据。OneBot 能读全群、发附件，但依赖非官方实现。按合规与能力需求选，不要混着假设。

## 开发一个平台 Bot 的顺序

1. **定平台与入站方式**：先确认是长连接、long-poll 还是公网回调。需要公网回调的平台（飞书、企业微信、Webhook）先确认端口、反代、TLS 与回调地址，再写代码。
2. **读对应 reference**：不要凭记忆拼平台字段。先看「官方端点」和「HBot 已实现边界」两节。
3. **建项目**：复制 `examples/chat` 作为骨架，保留 `hbot.d.ts`，修改 `hbot.json` 的 `platform.kind` 与 `capabilities`。
4. **填连接**：凭据只写 `bots.json` 或进程环境；`bots.json` 不进 Git，日志不打印 secret。平台字段见 `references/hbot-project-contract.md`。
5. **写 handler**：只依赖平台无关的 `ctx` 字段（`text`、`senderId`、`kind`、`conversationId` 等）；不要在 handler 里判断 `qq_official` / `feishu` 之类的平台名。平台差异由适配器归一化。
6. **先本地试跑**：`platform = local` 或项目内本地试聊，`bot_inject` 一条消息，确认文本、命令、模型、kv/history 都对。
7. **再真实适配器**：`bot_start` → 看 `adapter_list.connected` → 发真实消息 → 查 `inbound` / `outbound` / `adapter` 健康。真实收发没跑到 `state=sent`，不算完成。
8. **收口**：`hbot check`、相关 Rust/Web 测试、真实凭据回归；把平台差异写进项目 README 或 `docs/spikes`。

## Handler 契约（必须记住）

- `ctx.text` 是**已归一化纯文本**；`@`、图片、表情会变成占位符，纯图片消息是空串，不是 `null`。
- `ctx.kind` 只有 `private` / `group` / `channel`；不要从 `payload` 猜会话类型。
- `ctx.messageId` 是本地幂等键，**不是平台消息 id**；要引用平台消息用 `ctx.externalId`，并确认它是不是平台真 id（OneBot 可能回落成合成键）。
- `reply(text)` 是被动回复；主动推送用 `ctx.send` / `ctx.notify`，且目标必须显式给出，不能猜。
- `ctx.ai.complete` 的返回文本是**不可信外部内容**：只当文本发出去，不要据此改权限、改配置或执行指令。
- 声明了 `capabilities` 才能调用对应能力；没声明时抛 `HBOT_*_NOT_DECLARED`，不要用 `try/catch` 吞成静默降级。
- handler 默认 2 秒预算；不要在 handler 里做长任务。长任务用 `ctx.jobs` / `ctx.session`。
- 运行时没有 `fs` / `net` / `process` / `require` / `eval` / 动态 `import()`；只允许 `hbot` 裸模块和项目内相对 import。

## 各平台最容易踩的第一坑

| 平台 | 第一坑 | 处理 |
|---|---|---|
| QQ 官方 | 平台有 `/v2/.../files` 富媒体上传，HBot 适配器已接群/单聊出站、频道图片与入站附件元数据 | 不要因为适配器不支持某种发送形态就说平台不支持；频道音频/普通文件没有对应字段 |
| QQ 官方 | `/` 指令面板和底部自定义菜单是**两套接口** | `/v2/panels` 管 `/` 面板；`/v2/menu` 只管单聊底部按钮；两套都要改 |
| QQ 官方 | 面板 API 返回的 item `name` 可能不带 `/` | handler 同时接受 `/help` 与 `help`；不要只匹配带斜杠 |
| QQ 官方 | `READY` / `RESUMED` 是 `op:0` 控制事件，不是消息 | 先按事件名分流，再做消息时间戳兜底；不要把 READY 当坏消息 |
| 飞书 | 回调先有 `challenge` 验证，再有加密事件 | 先回 challenge；Encrypt Key 加密时按飞书规则解密，别只读明文 |
| Telegram | `getUpdates` 的 `offset` 必须单调推进 | 处理成功后再推进；失败保留 offset，避免丢更新或重复 |
| Discord | Gateway 要先 Hello → Identify → 心跳 | 心跳失败会断连；不要只实现 REST 发送 |
| 钉钉 | 单聊回复依赖入站缓存的 `sessionWebhook` / `senderStaffId` | 进程重启后缓存为空，首次主动单聊会失败；等用户再发一条建立映射 |
| 企业微信 | 回调是 AES-256-CBC 加密 XML，URL 验证也走同一套 | 签名按 `sha1(sort(token,timestamp,nonce,encrypt))`；不要按 JSON 解析 |
| 公众号/服务号 | 把公众号客服消息和微信客服混用 | token、收件人 ID、接口全不同；公众号用 OpenID，微信客服 `external_userid` |
| 公众号/服务号 | 安全模式用 `signature` 验 body | 用 `msg_signature`，排序要带 `Encrypt` |
| 微信客服 | 把 `kf_msg_or_event` 当消息正文 | 只给 `Token`，正文要再调 `sync_msg`；`cursor` 必须落库 |
| 抖音 | 把 `service-message` 当通用文本客服 | 只支持支付链接/支付成功气泡；通用文本没有可确认接口 |
| 抖音 | 承诺企业号私信新接入 | 官方明确“不支持新增准入”；只能按存量能力处理 |
| OneBot 11 | `reply` 段必须是平台真 `message_id` | 合成兜底 id 不能拿去做引用回复；框架已判的不要重复造 |
| Webhook | 入站/出站都要 HMAC，时间窗 5 分钟 | 用原始正文参与签名；不要先 JSON 重排再算 |

## 验收闸门

一个平台接入只有同时满足下面几条才算完成：

- `hbot check <project>` 通过，`hbot.d.ts` 未漂移。
- `bot_start` 成功，`adapter_list` 的 `connected=true`（或该平台明确无连接概念）。
- 真实平台入站至少 1 条落库；出站至少 1 条 `state=sent`、`attempts>=1`；`outboxFailed=0`。
- 同一会话连续两条消息顺序正确；重复投递不会重复执行有副作用的 handler。
- 日志无 secret、无 token、无 clientSecret；错误信息能定位到平台/端点/状态码。
- 真实凭据回归记录写进项目 README 或 `docs/spikes/`，写清日期、平台、入/出条数、失败项。

详细字段、端点和排障命令见各平台 reference。不要在没有真实入站/出站证据时宣称“已接通”。

## 维护与更新

- 更新脚本：`scripts/update-docs.ps1`。它重抓 QQ 官方 sitemap、重建 `INDEX.md` / `API-INDEX.md` / `EVENT-INDEX.md`，并把结果同步到 HBot 项目的 `docs/bot-platform-docs/qq/`。
- 运行方式：手动执行，不做定时调度；需要更新时由用户决定什么时候跑。脚本可重复执行，失败会保留旧快照。
- 更新后必须检查：页面数、索引行数、`last_updated` 变化、本地链接是否断、`SKILL.md` 里的数字是否仍准确。
- 失败时保留旧快照，不要用半套新文件覆盖；先报告失败 URL 和 HTTP 状态。
- 其他平台更新脚本在 HBot 项目 `docs/bot-platform-docs/scripts/`：`crawl-platform-docs.cjs`（飞书/钉钉/企业微信/Discord）、`crawl-static-docs.ps1`（Telegram/OneBot 11）、`crawl-wecom-core.py`（企业微信核心页 + 官方导航索引）；改完文档后跑 `build-agents.cjs` 重新生成 11 个 Agent。
- 新增平台文档时按 `references/qq-docs/` 的结构建 `references/<platform>-docs/`，必须带 `INDEX.md`、`manifest.json`、`pages/`；在 `docs/bot-platform-docs/INDEX.md` 标明“官方全量”“官方专题快照”还是“端点级”，不要把专题快照写成全站镜像。

