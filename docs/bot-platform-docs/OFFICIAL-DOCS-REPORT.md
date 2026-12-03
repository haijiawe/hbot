# 官方文档抓取报告

日期：2026-12-01

## 结论

QQ 是官方 sitemap 全量快照；其他平台也不是“搞不到”，已经拿到官方文档并落到 Skill、11 个 Agent 和项目副本。区别只在于覆盖口径：

- **官方原文（范围明确）**：QQ（官方 sitemap 全量）、Discord（官方仓库 `developers/` 全量）、OneBot 11（官方规范全量）、Telegram（官方 Bot API / Types / 入门 / FAQ 4 篇全文）。
- **官方专题快照**：飞书、钉钉、企业微信。按 HBot Bot 接入需要的消息、群、会话、事件、回调、鉴权、素材等主题筛选，不把直播、会议、审批、通讯录等无关页面塞进来。
- **官方页面快照（有限范围）**：微信（公众号/服务号 27 页 + 微信客服 18 页）和抖音（15 页）。只覆盖本轮实际能抓到的页面，不是全站镜像；这两套目前只有开发 Agent 和协议，HBot 尚无 `wechat_mp`、`wechat_kf`、`douyin` runtime adapter。

## 页面与索引

| 平台 | 本地页面 | 成功/总数 | 索引 | 体积 | 官方入口 |
|---|---:|---:|---|---:|---|
| QQ 官方 | 423 | 423 / 424 | `INDEX.md`、`API-INDEX.md`（54）、`EVENT-INDEX.md`（22） | 1.25 MB | `https://bot.q.qq.com/wiki/sitemap.xml` |
| 飞书 / Lark | 146 | 146 / 146 | `INDEX.md` | 3.28 MB | `https://open.feishu.cn/llms.txt` |
| 钉钉 | 233 | 233 / 233 | `INDEX.md` | 3.87 MB | `https://open.dingtalk.com/llms.txt` |
| Telegram | 4 | 4 / 4 | `INDEX.md` | 0.10 MB | `https://core.telegram.org/bots/api.md` |
| Discord | 189 | 189 / 189 | `INDEX.md` | 3.39 MB | `https://github.com/discord/discord-api-docs` |
| 企业微信 | 42 核心页 | 42 / 42 | `INDEX.md` + `OFFICIAL-INDEX.md`（986 页导航） | 0.61 MB | `https://developer.work.weixin.qq.com/document/path/90664` |
| 微信公众号/服务号 | 27 | 27 / 29 | `INDEX.md` | 0.21 MB | `https://developers.weixin.qq.com/doc/subscription/` |
| 微信客服 | 18 | 18 / 18 | `INDEX.md` | 0.07 MB | `https://developer.work.weixin.qq.com/document/path/94831` |
| 抖音开放平台 | 15 | 15 / 15（有正文的页面） | `INDEX.md` | 0.22 MB | `https://developer.open-douyin.com/docs/` |
| OneBot 11 | 19 | 19 / 19 | `INDEX.md` | 0.08 MB | `https://github.com/botuniverse/onebot-11` |

校验结果：9 套新文档均无空文件、`INDEX.md` 本地链接 0 断链；抖音 8 个原含 NUL 字节的页面已剥离并写回 UTF-8 无 BOM；所有文件路径已压到 240 字符以内，避免 Windows 长路径读不到。微信 MP 的 27 页中有 2 个官方页面 404，未生成；抖音另有部分官方页面正文为空或 404，未纳入，详见各自 `INDEX.md`。

## 覆盖内容

- 飞书：发送/回复/编辑/转发/撤回消息、消息内容结构、接收消息、图片/文件上传下载、群组、事件与回调、tenant_access_token、API 调用指南。
- 钉钉：机器人、群/单聊、会话、消息、互动卡片、Stream、事件订阅、回调、媒体上传；过滤掉直播、会议、日程、考勤、审批、通讯录等非 Bot 主题。
- Telegram：Bot API、Bot API Types、Bots 入门、Bot FAQ；发送、更新、附件、键盘、错误处理都能在全文里查。
- Discord：官方仓库 `developers/` 下 189 个 `.mdx`，覆盖 Gateway、资源、事件、权限、应用命令、消息组件等；API Reference 的交互式页面不在仓库 Markdown 中。
- 企业微信：认证、回调配置、加解密、应用消息、消息/事件/被动回复格式、群聊、素材、智能机器人、长连接、客服消息；另有 986 页服务端 API 官方导航，冷门接口可按索引定位。
- 微信（公众号/服务号）：URL 验证、安全模式 AES 回调、普通消息/事件接收、被动回复、客服消息、菜单、素材、用户信息、access_token/stable_token、接口限额与报警；XML 示例在官方 Markdown 源里被截断，字段表完整，reference 已按字段表重写。
- 微信客服：客服接入概述、企微共用回调、`kf_msg_or_event`、`sync_msg` 游标、`send_msg`、欢迎语、账号管理、客服链接、客户信息、撤回、素材、企业状态、错误码、access_token。
- 抖音：抖音 IM 客服工作台、客服私信支付气泡、接收私信/进入会话/已读/撤回/主动授权事件、主动私信、存量企业号私信、`client_token`、签名算法、DOP 事件列表。
- OneBot 11：通信、消息段、API、事件、扩展，官方规范全文。

## 已知缺口

- 企业微信只抓了 42 个核心页正文，986 页服务端 API 是导航索引；需要冷门接口时按 `OFFICIAL-INDEX.md` 再抓单页。
- 飞书/钉钉/企业微信不是全站镜像；需要全站时继续用抓取器补，但不要把专题快照说成“官网全量”。
- Discord API Reference 的交互式页面不在官方仓库 Markdown 中，需要时回官网查。
- 动态渲染的 tab、折叠表格可能只保留静态正文；关键字段以页面 frontmatter 的 `source` 回官方原文复核。
- 微信 MP 的 `api_getkflist`、`api_addkfaccount` 官方页面 404，未生成；不要用搜索摘要补成完整接口页。
- 微信客服原站 `kf.weixin.qq.com/api/fetchDocument` 不可直接用；本轮正文来自企业微信开发者中心 `docFetch/fetchCnt` 镜像，需按官方 page_id 追溯。
- 抖音部分页面（`send-message`、`query-authorize-atatus`、`proactive-message`、`douyin-laike-im-customer-service`、`basic-abilities/webhook`、DOP `message-solution`/`send-msg`）正文为空或 404，未纳入；`signature.md` 只覆盖 OpenAPI 请求签名，不覆盖 webhook 回调验签。
- 微信/抖音只到协议与接入设计；HBot 没有 `wechat_mp`、`wechat_kf`、`douyin` adapter，不能通过改 `bots.json` 直接运行。

## 复现命令

```powershell
# 飞书 / 钉钉 / 企业微信 / Discord
node docs/bot-platform-docs/scripts/crawl-platform-docs.cjs feishu
node docs/bot-platform-docs/scripts/crawl-platform-docs.cjs dingtalk
node docs/bot-platform-docs/scripts/crawl-platform-docs.cjs wecom
node docs/bot-platform-docs/scripts/crawl-platform-docs.cjs discord

# Telegram / OneBot 11
pwsh docs/bot-platform-docs/scripts/crawl-static-docs.ps1 telegram
pwsh docs/bot-platform-docs/scripts/crawl-static-docs.ps1 onebot11

# 企业微信核心页 + 官方服务端 API 导航
python -m pip install requests beautifulsoup4 markdownify
python docs/bot-platform-docs/scripts/crawl-wecom-core.py

# 微信/抖音本轮为一次性抓取（微信 MP 直取官方 .md；微信客服走 developer.work.weixin.qq.com/docFetch/fetchCnt；
# 抖音先解析 _ROUTER_DATA.redirectUrl 再取正文），尚未固化成仓库脚本；来源 URL 见各自 INDEX.md。
# 重新生成 11 个 Agent
node docs/bot-platform-docs/scripts/build-agents.cjs
```

不做定时调度；需要更新时手动跑。失败保留旧快照，先看失败 URL 和 HTTP 状态，不要用半套新文件覆盖。
