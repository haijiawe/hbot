# Bot 平台开发文档总索引

更新日期：2026-12-01

这份索引把 **HBot 项目内文档副本**、**已安装的 `bot-platform-development` Skill** 和 **各平台官方入口** 放在一起。先看本页，再按平台进入，不要一上来读全量目录。

## 先看哪里

| 目标 | 入口 |
|---|---|
| 开发界面里的平台 Agent 团队 | `docs/bot-platform-docs/AGENTS.md` |
| Agent 任务路由（项目内副本） | `docs/bot-platform-docs/SKILL.md` |
| 让 agent 开发/排查平台 Bot | Skill：`C:\Users\MSUser\AppData\Local\Doubao\User Data\Default\.doubao\agent_mode\workspace\.user_skills\bot-platform-development\SKILL.md` |
| QQ 官方文档全量快照 | `docs/bot-platform-docs/qq/INDEX.md` |
| QQ API 端点 | `docs/bot-platform-docs/qq/API-INDEX.md` |
| QQ 事件 | `docs/bot-platform-docs/qq/EVENT-INDEX.md` |
| 其他平台官方文档快照 | `docs/bot-platform-docs/official-docs/` |
| 其他平台抓取报告 | `docs/bot-platform-docs/OFFICIAL-DOCS-REPORT.md` |
| 各平台接入说明 | `docs/bot-platform-docs/platforms/` |
| 最近一次抓取结果 | `docs/bot-platform-docs/UPDATE-REPORT.md` |
| 项目结构与 handler 契约 | `docs/bot-platform-docs/platforms/hbot-project-contract.md` |

## 覆盖状态

| 平台 | 项目内文档 | 覆盖级别 | 官方入口 |
|---|---|---|---|---|
| QQ 官方机器人 | `qq/`（423 页 + 索引） | **官方 sitemap 全量正文快照** | `https://bot.q.qq.com/wiki/develop/api-v2/` |
| 飞书 / Lark | `official-docs/feishu/`（146 页 + INDEX） | **官方专题全文快照**（消息、群、事件回调、鉴权、API 调用） | `https://open.feishu.cn/document/` |
| Telegram | `official-docs/telegram/`（4 篇 + INDEX） | **官方关键文档全文**（Bot API / Types / 入门 / FAQ） | `https://core.telegram.org/bots/api` |
| Discord | `official-docs/discord/`（189 页 + INDEX） | **官方仓库 developers/ 全量** | `https://discord.com/developers/docs/` |
| 钉钉 | `official-docs/dingtalk/`（233 页 + INDEX） | **官方专题全文快照**（机器人、群/单聊、消息、卡片、事件） | `https://open.dingtalk.com/document/` |
| 企业微信 | `official-docs/wecom/`（42 核心页 + 986 页官方导航索引） | **核心页全文 + 官方服务端 API 全量索引** | `https://developer.work.weixin.qq.com/document/` |
| 微信公众号/服务号 | `official-docs/wechat-mp/`（27 页 + INDEX） | **官方页面快照**（非全站镜像） | `https://developers.weixin.qq.com/doc/subscription/` |
| 微信客服 | `official-docs/wechat-kf/`（18 页 + INDEX） | **官方页面快照**（企微文档镜像） | `https://developer.work.weixin.qq.com/document/path/94831` |
| 抖音开放平台 | `official-docs/douyin/`（15 页 + INDEX） | **官方页面快照**（非全站镜像） | `https://developer.open-douyin.com/docs/` |
| OneBot 11 | `official-docs/onebot11/`（19 页 + INDEX） | **官方规范全文** | `https://github.com/botuniverse/onebot-11` |
| Webhook | `platforms/webhook.md` | HBot 自有协议完整 | `docs/02-architecture.md`、`crates/hbot-adapters/src/platforms/webhook/` |
| local / custom | `platforms/local-custom.md` | HBot 自有协议完整 | `docs/19-custom-bot-runtime.md` |

> QQ 是唯一按官方 sitemap 全量抓的站点：424 个 URL，成功 423 个，唯一失败是官方 `404.html`。飞书/钉钉/企业微信是按 HBot 接入主题筛选的官方专题快照，不是全站镜像；Telegram/OneBot/Discord 是官方文档或官方仓库对应范围的全量。微信（27 + 18 页）和抖音（15 页）只覆盖本轮能抓到的官方页面，同样不是全站镜像；HBot 尚无 `wechat_mp`、`wechat_kf`、`douyin` runtime adapter。每个平台目录都有 `INDEX.md`，先看索引再点单页。

## 开发界面 Agent

`docs/bot-platform-docs/AGENTS.md` 列出 11 个可直接选择/安装的开发 Agent：QQ 官方、飞书、Telegram、Discord、钉钉、企业微信、微信、抖音、OneBot 11、Webhook/local/custom、跨平台验收。每个 Agent 是独立的 Skill 目录；平台 Agent 自带平台 reference 和对应官方文档快照，验收 Agent 带平台 reference 和跨平台闸门。QQ Agent 带 423 页全量 `qq-docs/`，飞书/钉钉/Telegram/Discord/企微/OneBot Agent 分别带 `feishu-docs/`、`dingtalk-docs/`、`telegram-docs/`、`discord-docs/`、`wecom-docs/`、`onebot11-docs/`；微信 Agent 带 `wechat-mp-docs/` 与 `wechat-kf-docs/`（45 页），抖音 Agent 带 `douyin-docs/`（15 页）。

HBot 当前没有 Slack、个人微信、WhatsApp 适配器，也没有 `wechat_mp`、`wechat_kf`、`douyin` runtime adapter。微信 Agent 只覆盖公众号/服务号与微信客服协议，抖音 Agent 只覆盖 IM 客服/私信协议；两者都先交付接入设计与 adapter 落地依据，不把改 `bots.json` 说成能直接跑。

## QQ 文档怎么读

1. 先看 `qq/API-INDEX.md` 找端点和频率限制。
2. 再看 `qq/EVENT-INDEX.md` 找事件名。
3. 字段、请求体、响应体、错误码，点对应的 `qq/pages/*.md`。
4. 同一能力在 `autogen` 接口页、`server-inter` 场景页、SDK 页可能重复；以 `autogen` 字段表和 `server-inter` 限制说明为准。
5. 页面 frontmatter 的 `source` / `last_updated` 是溯源信息；动态 tab 的字段回官方原文复核。

## Agent 上手顺序

1. **定平台**：读 Skill 的“平台矩阵”和“怎么选平台”。
2. **定入站**：长连接、long-poll、HTTP 回调三种先分清。
3. **读平台 reference**：只看目标平台，不要把所有平台一起读。
4. **建项目**：`examples/chat` 骨架 + `hbot.json` + `bots.json`。
5. **写 handler**：只用平台无关 `ctx`，不在 handler 里判断平台名。
6. **本地跑**：`local` 或本地试聊，先验证文本、命令、kv/history。
7. **真实跑**：`hbot check` → `bot_start` → 真实入站/出站 → `state=sent`。
8. **收口**：README/`docs/spikes` 写清日期、平台、入/出条数、失败项。

## 更新

- QQ 更新脚本：`C:\Users\MSUser\AppData\Local\Doubao\User Data\Default\.doubao\agent_mode\workspace\.user_skills\bot-platform-development\scripts\update-docs.ps1`
- 手动运行：`& "C:\Users\MSUser\AppData\Local\Doubao\User Data\Default\.doubao\agent_mode\workspace\.user_skills\bot-platform-development\scripts\update-docs.ps1"`
- 其他平台抓取：
  - `docs/bot-platform-docs/scripts/crawl-platform-docs.cjs`：飞书、钉钉、企业微信、Discord。
  - `docs/bot-platform-docs/scripts/crawl-static-docs.ps1`：Telegram、OneBot 11。
  - `docs/bot-platform-docs/scripts/crawl-wecom-core.py`：企业微信核心页 + 官方服务端 API 导航索引。
- 重新生成 11 个 Agent：`node docs/bot-platform-docs/scripts/build-agents.cjs`。会覆盖 `hbot-*` Agent 目录，不动其他 Skill。
- 更新后检查：页面数、索引行数、断链、`last_updated` 变化；失败保留旧快照并报告原因。
- 运行方式：手动执行；不做定时调度，用户需要时自己跑。

## 已知边界

- 飞书/钉钉/企业微信是“HBot 接入主题”的官方专题快照，不是全站镜像；本轮快照分别是飞书 146 页、钉钉 233 页、企业微信 42 个核心页 + 986 页导航，只覆盖 Bot、消息、群、会话、事件、回调、鉴权、素材等接入必需范围。
- 企业微信的 986 页服务端 API 导航已保存为 `official-docs/wecom/OFFICIAL-INDEX.md`；正文只抓了 42 个核心页。需要冷门接口时按索引再抓单页。
- Telegram 只抓官方 4 篇关键文档（Bot API、Types、入门、FAQ），不是整站镜像。
- 微信/抖音的页面数是本轮实际可抓到的官方页，不是全站镜像：公众号/服务号 27 页（2 个 `api_getkflist`/`api_addkfaccount` 页面官方 404），微信客服 18 页，抖音 15 页（部分页面正文为空或 404 未纳入）。缺页见各自 `INDEX.md` 与抓取报告。
- 微信/抖音目前只到协议、接入设计与官方文档，HBot 运行时没有 `wechat_mp`、`wechat_kf`、`douyin` adapter；真实收发验收要等 adapter 落地后另跑。
- Discord 抓的是官方仓库 `developers/` 下的 189 个 `.mdx`；API Reference 的交互式页面不在仓库 Markdown 中，需要时回官网查。
- QQ 全量快照保留正文，不保证每个运行时 tab 都渲染成静态；关键字段以 `source` 原文为准。
- 面板/菜单是开放平台管理 API，不在 QQ 适配器代码里；不要因为适配器没实现就以为平台没有。
- QQ 平台有富媒体上传 API；HBot QQ 适配器已接群/单聊出站、频道图片与入站附件元数据，频道音频/普通文件没有对应发送字段。
