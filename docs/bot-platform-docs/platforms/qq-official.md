# QQ 官方机器人（qq_official）

来源：QQ 开放平台 API v2 官方文档、`references/qq-docs/` 全量快照、`crates/hbot-adapters/src/platforms/qq/`、`docs/spikes/S9-e2e-qq-official.md`。快照日期：2026-12-01。

## 0. 先看完整文档快照

这份 reference 不再只是“HBot 已实现子集”的摘要。QQ 官方文档已经按官方 sitemap 抓成 423 个本地 Markdown 页面，放在：

| 文件 | 内容 |
|---|---|
| `references/qq-docs/INDEX.md` | 423 个页面的总索引，按章节分组，含本地文件、官方 URL、官方“上次更新” |
| `references/qq-docs/API-INDEX.md` | 54 个 API 端点：方法、路径、用途、频率限制、本地全文、官方原文 |
| `references/qq-docs/EVENT-INDEX.md` | 22 个事件页：事件说明、本地全文、官方原文 |
| `references/qq-docs/pages/` | 每个官方页面的正文快照；frontmatter 保留 `source`、`title`、`last_updated` |
| `references/qq-docs/crawl-results.json` | 抓取结果清单，记录成功/失败与每个 URL 的落盘文件 |

抓取口径：官方 `https://bot.q.qq.com/wiki/sitemap.xml` 共 424 个 URL，成功 423 个；唯一失败是官方 404 页面本身（`/wiki/404.html`），不是文档缺失。页面正文转 Markdown，表格保留为 Markdown 表格，代码块保留；页内的“请求/响应/错误码”折叠块会展开成静态文本。

为什么之前看起来“没搞全”：上一版把 reference 写成了 HBot 适配器实现摘要，只覆盖了 QQ 适配器实际用到的 `gateway`、单聊/群聊文本被动回复、面板和菜单；把官方已经提供、但 HBot 还没实现的富媒体上传、消息撤回、群管理、频道管理、互动回调等整块漏掉了。这是口径错误，不是官方文档没有这些内容。现在用完整快照 + 端点/事件索引把平台能力和适配器边界分开写。

## 1. 基址、版本与文档形态

| 用途 | 基址 | 鉴权 | 说明 |
|---|---|---|---|
| 机器人 OpenAPI / 网关 | `https://api.sgroup.qq.com` | `Authorization: QQBot <access_token>` | 取网关、发消息、群/频道/用户 API |
| 指令面板 / 自定义菜单 | `https://api.bot.qq.com` | `Authorization: QQBot <access_token>` | `/v2/panels`、`/v2/menu`；用错 host 会 `11001 不支持的调用` |
| 取 access token | `https://api.bot.qq.com/app/getAppAccessToken` | 无 | 官方 access-token 页面写的是这个地址；`bots.qq.com` 也见过可用，以官方和实际返回为准 |

### “同一个文档还能切换”指什么

QQ 官方文档不是一张单页，而是 sitemap 下几百个页面；同一个能力通常会同时出现在三种视图里：

- `api-v2/autogen/api/*`：自动生成的接口页，字段表、请求/响应、错误码最全。
- `api-v2/server-inter/*`：按场景写的手册页，会补充限制、示例、主动/被动消息规则。
- `api-v2/develop/pythonsdk/*`、`gosdk/*`：SDK 视图，字段名和调用形态与 HTTP 页不同，不能拿来当 HTTP 协议。

页内还会切换“请求 / 响应 / 错误码 / JSON 示例 / form-data 示例”等 tab。读文档时不能只抓默认 tab；关键字段至少交叉核对接口页和场景页。本快照保留的是页面正文的静态展开版本，若某个 tab 是运行时才渲染的，以 `source` 对应的官方原文为准。

版本上只使用 `api-v2`。不要拿旧版 v1 的路径、事件名或 `openid` 语义拼 v2 请求；HBot 适配器也只实现 v2。

## 2. 取 access token

```http
POST https://api.bot.qq.com/app/getAppAccessToken
Content-Type: application/json

{"appId":"<app_id>","clientSecret":"<client_secret>"}
```

成功：

```json
{"access_token":"<凭证>","expires_in":7200}
```

要点（官方 access-token 页）：

- `expires_in` 是**剩余**有效期，单位秒；官方说“目前是 7200 秒之内的值”，不要写死 7200。
- 有效期内重复获取会返回同一个 token；接近过期 60 秒内再取，会拿到新 token，旧 token 在这 60 秒内仍有效。
- 失败时 HTTP 仍可能是 200，业务错误在响应体 `code`；必须按 `code` 判断，不能只看 HTTP 状态。
- 业务错误码：`100001` 频率过高、`100007` AppID 无效/机器人状态异常、`100016` AppID 或 ClientSecret 不正确、`10004` 机器人不存在。
- token 只放内存/密钥库，日志只打印长度，不打印值。

## 3. 网关

```http
GET https://api.sgroup.qq.com/gateway
Authorization: QQBot <token>
```

返回 `{"url":"wss://api.sgroup.qq.com/websocket/"}`。官方频率限制 `2 QPM / 10 QPM burst`。

op 码（官方事件订阅页）：

| op | 含义 | 方向 |
|---|---|---|
| 0 | Dispatch | 下行事件 |
| 1 | Heartbeat | 双向 |
| 2 | Identify | 上行首连鉴权 |
| 6 | Resume | 上行续连 |
| 7 | Reconnect | 下行要求重连 |
| 9 | Invalid Session | 下行会话失效 |
| 10 | Hello | 下行握手，`d.heartbeat_interval` 毫秒 |
| 11 | Heartbeat ACK | 下行心跳回执 |
| 12 | HTTP Callback ACK | Webhook 回包 |
| 13 | 回调地址验证 | Webhook 验证 |

`READY` / `RESUMED` 是 `op:0` 控制事件，不是消息；归一化时先按事件名分流，非消息事件直接忽略，不要走消息时间戳兜底。

心跳周期取服务端 `heartbeat_interval`，不要写死。HBot 适配器实测 2026-11-16 为 `41250ms`；社区常写的 `45000` 不要照抄。

Identify 的 `token` 必须是 `QQBot <access_token>` 形态，不是裸 token；`intents` 是位掩码，`shard` 是 `[当前片, 总片数]`。默认群/单聊消息相关 intents 为 `1 << 25`；频道事件还需要额外的 intents 位，具体见官方事件订阅页和 `references/qq-docs/pages/develop__api-v2__dev-prepare__interface-framework__event-emit.md`。

## 4. 事件

官方 `autogen/event` 索引共 22 个事件页；频道消息事件等写在 `server-inter` 页面。完整清单见 `references/qq-docs/EVENT-INDEX.md`，找不到的事件名直接到 `references/qq-docs/INDEX.md` 搜。按场景分组：

| 分组 | 事件 |
|---|---|
| 消息 | `C2C_MESSAGE_CREATE`、`GROUP_AT_MESSAGE_CREATE`、`GROUP_MESSAGE_CREATE`、`AT_MESSAGE_CREATE`、`MESSAGE_CREATE`、`DIRECT_MESSAGE_CREATE` |
| 好友 | `FRIEND_ADD`、`FRIEND_DEL` |
| 单聊开关 | `C2C_MSG_RECEIVE`、`C2C_MSG_REJECT` |
| 群机器人 | `GROUP_ADD_ROBOT`、`GROUP_DEL_ROBOT`、`GROUP_JOIN_REQUEST` |
| 群开关 | `GROUP_MSG_RECEIVE`、`GROUP_MSG_REJECT` |
| 群成员 | `GROUP_MEMBER_ADD`、`GROUP_MEMBER_REMOVE` |
| 频道 | `GUILD_CREATE`、`GUILD_UPDATE`、`GUILD_DELETE`、`CHANNEL_CREATE`、`CHANNEL_UPDATE`、`CHANNEL_DELETE` |
| 互动/订阅 | `INTERACTION_CREATE`、`SUBSCRIBE_MESSAGE_STATUS` |

消息事件关键字段（`d`）：

```json
{
  "id": "消息 id",
  "content": "正文",
  "timestamp": "2026-12-01T01:31:00+08:00",
  "author": { "id": "user_openid", "member_openid": "..." },
  "group_openid": "群 openid",
  "mentions": [{ "id": "...", "is_you": true }],
  "message_scene": { "ext": ["msg_idx=..."] }
}
```

HBot 适配器的实测差异：

- 真凭据抓到群 @ 事件是 `GROUP_MESSAGE_CREATE`，不是文档/社区常写的 `GROUP_AT_MESSAGE_CREATE`；适配器两个名字都认，新代码也要兼容两个名字。
- 适配器只处理单聊/群聊文本消息；`attachments` 恒为空，图片/文件入站没有归一化。平台事件里有富媒体，但适配器没做。
- `mentions[].is_you=true` 用于判定被 @；群聊 @ 文本要剥掉 `<@!...>` / `mentions` 标记，只留用户正文。
- `senderId` 取 `author.member_openid` / `author.id`；`conversationExternalId` 取 `group_openid` 或单聊 openid。
- 纯图片/表情没有文本时 `ctx.text == ''`，不是 `null`。

## 5. 发消息

| 场景 | 端点 | 说明 |
|---|---|---|
| 单聊文本/富媒体 | `POST /v2/users/{user_openid}/messages` | 被动回复带 `msg_id` 或 `event_id` |
| 单聊流式 | `POST /v2/users/{user_openid}/stream_messages` | 流式发送；群消息不支持流式参数 |
| 单聊撤回 | `DELETE /v2/users/{user_openid}/messages/{message_id}` | 撤回自己发的消息 |
| 群聊文本/富媒体 | `POST /v2/groups/{group_openid}/messages` | 被动回复带 `msg_id` 或 `event_id` |
| 群聊撤回 | `DELETE /v2/groups/{group_openid}/messages/{message_id}` | 撤回自己发的消息 |
| 子频道消息 | `POST /channels/{channel_id}/messages` | 频道场景；HBot 已实现文本与图片（multipart `file_image`），音频/普通文件本地明确拒绝 |
| 频道私信 | `POST /dms/{guild_id}/messages` | 频道私信；HBot 适配器未实现 |
| 互动回调 | `PUT /interactions/{interaction_id}` | 按钮/互动事件响应；HBot 适配器未实现 |

最小文本回复：

```json
{
  "content": "pong",
  "msg_type": 0,
  "msg_id": "<入站 d.id>",
  "msg_seq": 1
}
```

要点：

- **被动回复**必须带 `msg_id`（入站 `d.id`）或 `event_id`；不带走主动消息，需要平台授予主动推送权限并受频控。
- `msg_seq` 是同一 `msg_id` 下的回复序号，递增；相同的 `msg_id + msg_seq` 重复发送会被平台判重失败。HBot 适配器用有界 LRU 维护这个序号。
- 单聊被动回复有效期 **60 分钟**，每条消息最多回复 **4 次**；群聊被动回复有效期 **60 分钟**，每条消息最多 **5 次**，机器人开发者是群主/管理员时 **50 次**。
- 群消息可以用群消息的 `msg_id` 调单聊发送接口，私聊回复发送者；要求用户与机器人为好友，有效期和次数按群消息规则，且与群内回复共用同一个 `msg_id` 的上限。
- `msg_type`：`0` 纯文本 `content`，`2` Markdown `markdown`，`6` 输入中状态 `input_notify`（单聊），`7` 富媒体 `media`，`8` 图文卡片 `card`。传了 `markdown` 后 `content` 必须为空；`msg_type` 与内容字段不匹配会报 `22006`。
- 主动消息频控：群聊企业/个人身份证认证 `60/qpm`、未认证 `30/qpm`；单聊企业/个人认证 `10/qps`、未认证 `5/qps + 30/qpm`；单关系维度 `20/qpm`，每个群/好友每天最多接收 1000 条。
- `message_reference.message_id` 用于引用回复；非机器人消息从事件 `message_scene.ext` 的 `msg_idx` 取，机器人自己发的消息从响应 `ext_info.ref_idx` 取。
- 频道消息支持 `content`、`embed`、`ark`、`image`/`file_image`、`markdown`，至少一个；被动回复用 `msg_id` 或 `event_id`，主动消息受频道频控。
- 出站失败要保留平台 `code` / `message`，不要只报“发送失败”。

## 6. 富媒体上传（适配器已接群/单聊出站与频道图片）

官方 v2 提供单聊/群聊富媒体上传。HBot 适配器已经实现**群聊/单聊出站附件**：附件先按二进制直传上传，拿到 `file_info` 后发 `msg_type=7`；频道图片走频道消息端点的 multipart `file_image`。入站 `d.attachments` 已归一化为共用附件元数据（URL/文件名/大小/宽高），不代下载。

| 场景 | 上传端点 | 预上传 | 分片完成 |
|---|---|---|---|
| 单聊 | `POST /v2/users/{user_openid}/files` | `POST /v2/users/{user_id}/upload_prepare` | `POST /v2/users/{user_id}/upload_part_finish` |
| 群聊 | `POST /v2/groups/{group_openid}/files` | `POST /v2/groups/{group_id}/upload_prepare` | `POST /v2/groups/{group_id}/upload_part_finish` |

支持三种上传方式：

1. **URL 上传**：传 `url`，平台下载并转存；服务端下载可能失败。
2. **分片上传合并**（推荐）：`upload_prepare` 拿 `upload_id`、`block_size`、预签名 URL；逐片 `PUT`；每片调 `upload_part_finish`；最后带 `upload_id` 调 `files` 合并。
3. **二进制直传**：`file_data` 直接传，限制 5MB 以内。

`file_type`：`1` 图片（png/jpg，软限 20MB、硬限 200MB）、`2` 视频（mp4，软限 30MB、硬限 200MB）、`3` 语音（silk，软限 20MB、硬限 200MB）、`4` 文件（软限/硬限 200MB）。超过软限会降级为文件类型，超过硬限报错。

上传响应关键字段：`file_uuid`、`file_info`、`ttl`、`id`（仅 `srv_send_msg=true`）、`raw_url`（仅分片合并且图片/视频/语音）。`file_info` 是序列化数据，不要解析，直接透传给发送接口的 `media.file_info`。`ttl=0` 表示长期有效。

发送富媒体：`msg_type=7`，`media: {"file_info":"<上传返回的 file_info>"}`。`srv_send_msg=false` 时只上传不发送，后续再发消息；`srv_send_msg=true` 会直接发一条并占用主动消息频次。

## 7. `/` 指令面板（`/v2/panels`）

基址 `https://api.bot.qq.com`，不是 `api.sgroup.qq.com`。

| 操作 | 方法与路径 |
|---|---|
| 列出 | `GET /v2/panels?scope=c2c&limit=50` |
| 创建 | `POST /v2/panels` |
| 详情 | `GET /v2/panels/{panel_id}` |
| 修改 | `PUT /v2/panels/{panel_id}` |
| 删除 | `DELETE /v2/panels/{panel_id}` |
| 改关联对象 | `PUT /v2/panels/{panel_id}/target` |

`scope`：`c2c` / `group` / `channel` / `dm`；`target_type`：`all` / `specific`（仅 c2c/group）。一个 Bot 最多 20 个面板，一个面板最多 20 个 item。列表返回 `records[]`（含 `panel_id`、`scope`、`target_type`、`panel`、`version`）、`next_cursor`、`is_end`；`limit` 默认 20、最大 50。

item：

```json
{
  "type": "command",
  "name": "help",
  "desc": "查看命令帮助"
}
```

- `type=command`：点击后把 `name` 填入输入框；`name` 最多 14 字符。
- `type=link`：跳转链接；`link` 必须 https。
- `only_admin`：是否仅管理员可点。

**平台会把 item `name` 归一化**：即使你写 `/help`，GET 回来可能是 `help`。所以 handler 要同时接受 `/help` 和 `help`，不要只匹配带斜杠。

修改示例：

```json
{
  "panel": {
    "items": [
      { "type": "command", "name": "help", "desc": "查看命令帮助" },
      { "type": "command", "name": "ping", "desc": "测试响应" },
      { "type": "command", "name": "count", "desc": "查看本会话发言次数" },
      { "type": "command", "name": "reset", "desc": "清空本会话上下文" }
    ],
    "remark": "hbot qq-chat：基础聊天命令"
  }
}
```

`PUT` 返回的 `version` 可用于判断是否更新；更新后 GET 复核 item 名称。面板创建 `10 QPM`、列表 `30 QPM`；具体以 `references/qq-docs/API-INDEX.md` 和页面原文为准。

## 8. 单聊底部自定义菜单（`/v2/menu`）

**这是和 `/` 面板完全不同的接口**，只支持 C2C 单聊，设置后对所有用户生效。

| 操作 | 方法与路径 |
|---|---|
| 查询 | `GET /v2/menu` |
| 修改 | `PUT /v2/menu` |

```json
{
  "menu": {
    "items": [
      { "type": "send_message", "name": "帮助", "send_message": "/help" },
      { "type": "send_message", "name": "响应", "send_message": "/ping" },
      { "type": "send_message", "name": "次数", "send_message": "/count" },
      { "type": "send_message", "name": "清空", "send_message": "/reset" }
    ]
  }
}
```

- 最多 10 个按钮；`name` 最多 10 字符（一个中文算 2）。
- `type`：`switch` / `send_message` / `link` / `menu`；`menu` 子菜单最多 5 个，二级只能是 `send_message` / `link`。
- `PUT` 覆盖完整菜单，不是追加；先 GET 备份旧菜单。
- 客户端有缓存：API 改完后，退出当前聊天再进或重启 QQ 才能看到；GET 返回新菜单不代表客户端立刻刷新。
- 频率限制：菜单 `PUT` 5 QPM；批量更新要串行 + 退避，不要并发刷。

## 9. 群、频道、用户管理

完整端点见 `references/qq-docs/API-INDEX.md`；这里只列能力面，避免把“适配器没实现”误写成“平台没有”。HBot 适配器当前已接群禁言/解禁、踢人、撤回、入群申请列表（`ctx.group.listJoinRequests`）、入群申请审批（`approve_join` / `reject_join`，可带 `join_request_id` 精确审批，拒绝可带理由并拉黑）、独立群黑名单增删（`add_blacklist` / `remove_blacklist`）、群黑名单分页查询（`ctx.group.listBlacklist`）、群成员分页查询（`ctx.group.listMembers`）与机器人级自动审批策略（`ctx.group.listJoinApprovalStrategies` / `createJoinApprovalStrategy` / `updateJoinApprovalStrategy` / `deleteJoinApprovalStrategy` / `executeJoinApprovalStrategy` / `updateJoinApprovalWhitelist`）；频道管理等仍是平台有、适配器未接。

| 能力组 | 代表端点 |
|---|---|
| 群信息 | `GET /v2/groups/{group_openid}/info`、`GET /v2/groups/{group_openid}/bot_state` |
| 群成员 | `GET /v2/groups/{group_openid}/members`、`GET /v2/groups/{group_openid}/members/{member_openid}`、`POST /v2/groups/{group_openid}/batch_remove_members` |
| 入群申请 | `GET /v2/groups/{group_openid}/join_request_list`、`POST /v2/groups/{group_openid}/approval_join_request/{member_openid}` |
| 自动审批策略 | `POST/GET /v2/groups/join_approval_strategy`、`PATCH/DELETE /v2/groups/join_approval_strategy/{strategy_id}`、`POST .../{strategy_id}/execute`、`POST .../{strategy_id}/whitelist_users` |
| 群黑名单 | `GET/POST /v2/groups/{group_openid}/member_blacklist` |
| 群禁言 | `GET/POST /v2/groups/{group_openid}/restrict_chat_setting` |
| 频道管理 | `GET /guilds/{guild_id}`、`GET/POST /guilds/{guild_id}/channels`、`GET/PATCH/DELETE /channels/{channel_id}` |
| 机器人信息 | `GET /users/@me`、`GET /users/@me/guilds`、`POST /v2/generate_url_link` |
| 用户信息 | `GET /v2/users/{user_openid}/info` |
| 互动 | `PUT /interactions/{interaction_id}` |
| 网关 | `GET /gateway` |

频道还有公告、置顶、日程、论坛、音频、身份组、子频道权限、API 权限等页面，全部在 `references/qq-docs/pages/develop__api-v2__server-inter__channel__*`。不要因为 HBot 适配器只做消息，就以为这些 API 不存在。

## 10. 常见错误

| 现象 | 根因 | 处理 |
|---|---|---|
| `11001 不支持的调用` / `40011002` | 用 `api.sgroup.qq.com` 调 `/v2/panels` 或 `/v2/menu` | 改用 `https://api.bot.qq.com` |
| 输入 `/` 看不到新命令 | 只改了 `/v2/panels`，没改 `/v2/menu`；或客户端缓存 | 两套都改；退出聊天/重启 QQ |
| 底部还是旧按钮 | 旧自定义菜单未覆盖 | `PUT /v2/menu` 覆盖；先备份 |
| 面板点击插入 `help` 不命中 | handler 只匹配 `/help` | 同时接受 `help` 与 `/help` |
| 回复发不出去 | 缺 `msg_id`/`event_id`/`msg_seq`，或被动窗口过期 | 带 `d.id` 与递增 `msg_seq`；超时改主动消息 |
| `40054005 消息被去重` | 同一个 `msg_id + msg_seq` 重复发送 | 每次回复递增 `msg_seq` |
| `40034128 被动回复时间或次数超限` | 超过 60 分钟或回复次数上限 | 尽快回复；长任务改主动消息/作业后推送 |
| `40034006 消息内容违规` | 内容安全拦截 | 修改内容；不要重试同一文本 |
| 日志出现 READY 缺时间戳警告 | 把 `op:0` 控制事件当消息 | 先按事件名分流，非消息事件直接 `Ok(None)` |
| 群消息只收到 @ | 官方群机器人在非全量模式下只给 @ 消息 | 这是平台限制；要读全群用 OneBot/NapCat，不要误判为适配器 bug |
| 附件发不出去 | 检查附件是否超过 5 MiB、会话是否频道、频道附件是否图片 | 群/单聊已接二进制直传；频道图片走 multipart `file_image`，频道音频/普通文件没有对应字段 |

## 11. HBot 适配器边界（2026-12-04）

- `platforms/qq/auth.rs`：token 单飞 + 缓存 + 提前续期；`expires_in` 按剩余时间算。
- `platforms/qq/client.rs`：`GET /gateway` 拿 wss；Hello → Identify → 心跳；READY/RESUMED 分流。
- `platforms/qq/normalize.rs`：归一化单聊/群聊/频道 @ 文本消息、`d.attachments` 与群成员事件；`attachments` 映射 image/audio/file，语音优先 `voice_wav_url`。
- `platforms/qq/send.rs`：实现群/单聊文本被动回复、主动消息、频道文本消息（`/channels/{channel_id}/messages`）、频道图片（multipart `file_image`），群/单聊富媒体上传 + `msg_type=7` 发送，入群申请列表（`GET /v2/groups/{group_openid}/join_request_list`，`cursor` / `limit`，默认 20、最大 50，`next_cursor` 空串末页），入群审批（`POST /v2/groups/{group_openid}/approval_join_request/{member_openid}`，`op=approve/decline`，可带 `join_request_id`；拒绝可带 `reject_reason` 与 `add_to_member_blacklist`），独立群黑名单增删（`POST /v2/groups/{group_openid}/member_blacklist`，`op=add/del`，单成员；`fail_openids` 非空报错），群黑名单分页查询（`GET /v2/groups/{group_openid}/member_blacklist`，`cursor` / `limit`，默认 20、最大 100，`next_cursor` 空串末页），群成员分页查询（`GET /v2/groups/{group_openid}/members`，平台只有 `cursor`、没有 `limit`，每次最多 30 条；适配器用 `m:{offset}:{platformCursor}` 本地游标按调用方 `limit` 切片，`member_openid` / `username` / `member_role` / `bot` / `union_openid`），以及机器人级自动审批策略六端点（`GET/POST /v2/groups/join_approval_strategy`、`PATCH/DELETE /v2/groups/join_approval_strategy/{strategy_id}`、`POST .../{strategy_id}/execute`、`POST .../{strategy_id}/whitelist_users`；创建/修改的 `is_enable` 转 `on`/`off`，执行无请求体）；群/单聊附件走二进制直传，5 MiB 上限。频道音频/普通文件、频道键盘、附件+键盘组合明确报错，不静默丢弃。
- 面板/菜单不在适配器里，属于开放平台管理 API；用 `api.bot.qq.com` 单独调用。
- 平台能力面远大于适配器：频道管理等已有官方 API，但 HBot 还没有对应实现。入群申请列表已接（`listJoinRequests`），但只做单页查询，不自动翻页、不落库；群黑名单增删与分页查询也已接（`listBlacklist`），但该接口目前是平台内邀能力，未获白名单会返回 `11253`。群成员列表已接（`listMembers`），同样要求机器人为群管理员且属于内邀能力。自动审批策略的列表 / 创建 / 修改 / 删除 / 执行 / 白名单修改已接，但 `execute` 只是提交平台异步扫描（约 10 分钟），适配器不轮询扫描结果；创建策略要求机器人是群管理员。写 Skill/文档时必须分开说“平台有”和“HBot 已接”。

## 12. 验收清单

- `GET /gateway` 返回 wss；`adapter_list.connected=true`。
- 单聊发 `/help`、`/ping`，有真实回复；`outbound.state=sent`。
- 群聊 @ 机器人发一条，`mentions[].is_you=true`，正文去掉了 @ 标记。
- `/` 面板 GET 返回 4 个 item；底部 `/v2/menu` GET 返回 4 个按钮；客户端重进后可见。
- 连续两条回复的 `msg_seq` 递增；重复投递不会重复执行有副作用的 handler。
- 日志无 secret、无 token、无 clientSecret；错误信息能定位到平台/端点/状态码。
- 如果声称支持附件，必须补真实上传 + 发送 + 入站归一化证据；只改文档不算接入。
- 如果声称支持入群审批，必须补真实入群申请 + `approve_join` / `reject_join` 的 `state=sent` 或平台成功证据；假平台只证明请求形状。申请列表还必须证明游标翻页与 `join_request_id` 能对回同一条申请，不能只比对“返回了一个数组”。

## 13. 文档地图

- 总索引：`references/qq-docs/INDEX.md`
- 端点索引：`references/qq-docs/API-INDEX.md`
- 事件索引：`references/qq-docs/EVENT-INDEX.md`
- 全量正文：`references/qq-docs/pages/`
- 官方总览：`https://bot.q.qq.com/wiki/develop/api-v2/`
- 官方接口索引：`https://bot.q.qq.com/wiki/develop/api-v2/autogen/`
- 官方 sitemap：`https://bot.q.qq.com/wiki/sitemap.xml`

字段/限制与仓库实现冲突时，先按官方页面核对，再用真实 API 返回修正，不要靠记忆写死。快照有“上次更新”时间；超过一个发布周期，重新抓 sitemap 并 diff `INDEX.md`。

