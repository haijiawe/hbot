# Discord Bot（Gateway v10）

来源：Discord Developer Docs（`https://discord.com/developers/docs/reference`）、`crates/hbot-adapters/src/platforms/discord/mod.rs`。日期：2026-12-01。

## 1. 接入方式

Discord 是 Gateway WebSocket 长连接 + REST 出站。

`bots.json`：

```json
{
  "platform": "discord",
  "appId": "123456789012345678",
  "token": "Bot token（不要带 Bot 前缀，适配器自己加）"
}
```

API 基址默认 `https://discord.com/api/v10`。

## 2. 取 Gateway 地址

```http
GET /gateway/bot
Authorization: Bot <YOUR_BOT_TOKEN>
```

返回 `url`（wss）、`shards`、`session_start_limit`。用 `url + "?v=10&encoding=json"` 连接。

## 3. Gateway 握手

| op | 含义 |
|---|---|
| 10 | Hello（含 `heartbeat_interval`） |
| 2 | Identify |
| 1 | Heartbeat |
| 11 | Heartbeat ACK |
| 0 | Dispatch（READY / MESSAGE_CREATE 等） |
| 6 | Resume |
| 7 | Reconnect |
| 9 | Invalid Session |

Identify 形状：

```json
{
  "op": 2,
  "d": {
    "token": "<bot token>",
    "intents": 37377,
    "properties": { "os": "windows", "browser": "hbot", "device": "hbot" }
  }
}
```

`intents` 是位掩码：`GUILDS=1<<0`、`GUILD_MESSAGES=1<<9`、`DIRECT_MESSAGES=1<<12`、`MESSAGE_CONTENT=1<<15`。要读消息正文，必须在 Developer Portal 打开 **MESSAGE_CONTENT** privileged intent，否则 `content` 为空。

心跳：Hello 后按 `heartbeat_interval` 发 `{"op":1,"d":<last_seq>}`；没 ACK 要重连。READY 里有 `session_id` / `resume_gateway_url`；断线可 Resume。

## 4. 入站消息

`MESSAGE_CREATE` 的 `d`：

```json
{
  "id": "message id",
  "channel_id": "channel id",
  "guild_id": "guild id（私聊没有）",
  "author": { "id": "user id", "bot": false },
  "content": "你好",
  "message_reference": { "message_id": "被回复消息 id" },
  "attachments": [{ "id": "...", "filename": "a.png", "size": 1234, "url": "https://..." }]
}
```

归一化：

- `guild_id` 存在 → group；否则 private（DM）。
- `externalId` 用 `message.id`；`conversationExternalId` 用 `channel_id`；`senderId` 用 `author.id`。
- 自己发的消息要过滤 `author.bot` / `author.id == bot id`，否则会自回环。

## 5. 出站：文本

```http
POST /channels/{channel_id}/messages
Authorization: Bot <YOUR_BOT_TOKEN>
Content-Type: application/json

{
  "content": "pong",
  "message_reference": { "message_id": "入站消息 id" }
}
```

- 文本上限 2000 字符；超长自己分段。
- `message_reference` 是引用回复；不传就是普通消息。
- 429 返回 `retry_after`（秒），按它退避。

## 6. 图片 / 文件

Discord 附件用 multipart：

```text
POST /channels/{channel_id}/messages
Content-Type: multipart/form-data

payload_json={"content":"图片","attachments":[{"id":"0","filename":"a.png"}]}
files[0]=@a.png
```

HBot 适配器用 `payload_json + files[0]`；源文件上限 5 MiB。不要用 JSON body 直接塞 base64。

## 7. 常见错误

| 现象 | 根因 | 处理 |
|---|---|---|
| `content` 为空 | 没开 MESSAGE_CONTENT intent | Developer Portal 打开 privileged intent，并重新 Identify |
| 401 Unauthorized | token 带了 `Bot ` 前缀或已重置 | `bots.json` 存纯 token；适配器加 `Authorization: Bot` |
| 403 Missing Access | Bot 没进频道/没权限 | 邀请 Bot、给 Send Messages / Read Message History |
| 断线重连风暴 | 没按 heartbeat_interval 发心跳 | 实现 Hello → 心跳 → ACK 检测 |
| 附件 400 | 用 JSON 发文件 | 用 `payload_json` + `files[0]` multipart |

## 8. 官方文档

- Gateway：`https://discord.com/developers/docs/events/gateway`
- Gateway v10：`https://discord.com/developers/docs/reference#gateway`
- 创建消息：`https://discord.com/developers/docs/resources/message#create-message`
- Intents：`https://discord.com/developers/docs/topics/gateway#gateway-intents`

## 9. HBot 边界

- Gateway v10：Hello → Identify → 心跳；文本出站；附件 `payload_json + files[0]`。
- `bots.json` 必填 `appId`（Application ID）与 `token`。
- 入站附件目前只保留元数据；出站附件按本地路径读取。
- 真实验收至少 `GET /users/@me` + 一条频道消息；loopback 假 Gateway 只证明握手。
