# 钉钉（DingTalk Stream 模式）

来源：钉钉开放平台文档（`https://open.dingtalk.com/document/`）、`crates/hbot-adapters/src/platforms/dingtalk/mod.rs`。日期：2026-12-01。

## 1. 接入方式

钉钉机器人用 **Stream 模式**：先 `POST /v1.0/gateway/connections/open` 换 `endpoint` + `ticket`，再连 WebSocket；不需要公网回调。

`bots.json`：

```json
{
  "platform": "dingtalk",
  "appId": "dingxxxx（ClientID / AppKey）",
  "clientSecret": "应用 AppSecret"
}
```

## 2. 建连

```http
POST https://api.dingtalk.com/v1.0/gateway/connections/open
Content-Type: application/json

{
  "clientId": "<ClientID>",
  "clientSecret": "<ClientSecret>",
  "subscriptions": [{ "type": "CALLBACK", "topic": "/v1.0/im/bot/messages/get" }],
  "ua": "hbot/0.1"
}
```

返回 `endpoint`（wss）+ `ticket`。连接 `endpoint?ticket=<urlencoded>`。

每收到一帧 CALLBACK，要回 ACK：

```json
{"code":200,"headers":{"messageId":"<帧里的 messageId>"},"message":"OK"}
```

不回 ACK 平台会重推；断线按 1/2/4…30 秒退避，重连前**重新 open** 拿新 ticket。

## 3. 入站消息

`data` 关键字段：

```json
{
  "msgId": "msg id",
  "conversationId": "cidxxx",
  "conversationType": "1",
  "senderStaffId": "staff id",
  "senderNick": "张三",
  "text": { "content": " 你好" },
  "msgtype": "text",
  "sessionWebhook": "https://...",
  "sessionWebhookExpiredTime": 1700000000000
}
```

- `conversationType`：`1` 单聊，`2` 群聊。
- 单聊的 `userIds` 必须用 `senderStaffId`；**不能拿 conversationId 冒充 userId**。
- `sessionWebhook` 是带临时凭证的 URL，不落日志、不持久化；按会话缓存最近一次入站路由。
- 群聊 `conversationId` 用作 `openConversationId`；单聊也用 conversationId 做本地会话键。

## 4. 出站

取 token：

```http
POST https://api.dingtalk.com/v1.0/oauth2/accessToken
{"appKey":"<ClientID>","appSecret":"<ClientSecret>"}
```

返回 `accessToken` / `expireIn`；请求头 `x-acs-dingtalk-access-token: <token>`。

群聊：

```http
POST /v1.0/robot/groupMessages/send
{
  "robotCode": "<ClientID>",
  "openConversationId": "cidxxx",
  "msgKey": "sampleText",
  "msgParam": "{\"content\":\"pong\"}"
}
```

单聊：

```http
POST /v1.0/robot/oToMessages/batchSend
{
  "robotCode": "<ClientID>",
  "userIds": ["<senderStaffId>"],
  "msgKey": "sampleText",
  "msgParam": "{\"content\":\"pong\"}"
}
```

要点：

- `msgParam` 是**字符串化 JSON**。
- 单聊缺少 `senderStaffId`（本进程没收到该会话入站）会明确报错；等用户再发一条建立映射，不要猜 userId。
- 有 `reply_to` 且 `sessionWebhook` 未过期时，优先走 `sessionWebhook` 被动回复：

```json
{"msgtype":"text","text":{"content":"pong"}}
```

- 进程重启后路由缓存为空，首次主动单聊会失败，这是已知边界。

## 5. 图片 / 文件

媒体上传走旧版 OAPI：

```http
POST https://oapi.dingtalk.com/media/upload?access_token=<token>
Content-Type: multipart/form-data

type=image   # 或 file
media=@a.png
```

返回 `media_id`。发送模板：

- 图片：`msgKey=sampleImageMsg`，`msgParam={"photoURL":"<media_id>"}`
- 文件：`msgKey=sampleFile`，`msgParam={"mediaId":"<media_id>","fileName":"a.pdf","fileType":"pdf"}`

## 6. 常见错误

| 现象 | 根因 | 处理 |
|---|---|---|
| 单聊发不出：缺少 senderStaffId | 进程没收到该会话入站 | 等用户再发一条；不要拿 conversationId 当 userId |
| 被动回复失败：sessionWebhook 不可用 | 进程重启/过期 | 去掉 `reply_to` 改主动发送，或等新入站 |
| 消息重复 | 没回 ACK | 每帧回 ACK，messageId 对齐 |
| 断线不恢复 | 重连没重新 open | 每次重连重新换 ticket |
| 401 | token 过期/字段名错 | 检查 `accessToken` 与 `x-acs-dingtalk-access-token` |

## 7. 官方文档

- Stream 模式：`https://open.dingtalk.com/document/orgapp/stream`
- 机器人发送群消息：`https://open.dingtalk.com/document/orgapp/robot-send-group-messages`
- 机器人发送单聊：`https://open.dingtalk.com/document/orgapp/robot-send-one-to-one-messages`
- 媒体上传：`https://open.dingtalk.com/document/orgapp/upload-media-files`

## 8. HBot 边界

- Stream WebSocket：open → ACK → 退避重连。
- 文本、图片、文件出站；单聊路由进程内缓存。
- 入站只归一化文本；富媒体保留原始 payload，未结构化。
- 真实验收至少一条真实单聊 + 一条群聊；假 WebSocket 只证明协议。
