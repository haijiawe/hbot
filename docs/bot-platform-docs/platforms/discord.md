# Discord Bot（Gateway v10）

来源：Discord Developer Docs（`https://discord.com/developers/docs/reference`）、`crates/hbot-adapters/src/platforms/discord/mod.rs`。日期：2026-12-04。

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
    "intents": 37379,
    "properties": { "os": "windows", "browser": "hbot", "device": "hbot" }
  }
}
```

`intents` 是位掩码：`GUILDS=1<<0`、`GUILD_MEMBERS=1<<1`、`GUILD_MESSAGES=1<<9`、`DIRECT_MESSAGES=1<<12`、`MESSAGE_CONTENT=1<<15`。`GUILD_MEMBERS` 是特权 intent，用来收成员加入/退出；未在 Developer Portal 打开时 Gateway 会以 `4014` 关闭。要读消息正文，必须打开 **MESSAGE_CONTENT**，否则 `content` 为空。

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

## 7. 群管动作

Discord 的群管接口都先由频道 ID 反查 `guild_id`（`GET /channels/{channel_id}`），成员事件用 `guild:<guild_id>` 合成会话时直接取后缀。

| 契约动作 | Discord 请求 | 要点 |
|---|---|---|
| `mute` / `unmute` | `PATCH /guilds/{guild}/members/{user}`，`communication_disabled_until` | `null` 解禁；单次最长 28 天；需要 `MODERATE_MEMBERS` |
| `kick` | `DELETE /guilds/{guild}/members/{user}` | 不是封禁，成员可重新加入；需要 `KICK_MEMBERS` |
| `recall` | `DELETE /channels/{channel}/messages/{id}` | 需要 `MANAGE_MESSAGES` |
| `set_card` | `PATCH /guilds/{guild}/members/{user}`，`nick` | 空串清除昵称；≤32 字符；需要 `MANAGE_NICKNAMES` |

`set_admin` / `set_whole_ban` / `set_title` 没有通用等价接口，返回 `HBOT_GROUP_UNSUPPORTED`；入群审批也没有对应动作，成员加入事件只是通知。

## 8. 常见错误

| 现象 | 根因 | 处理 |
|---|---|---|
| `content` 为空 | 没开 MESSAGE_CONTENT intent | Developer Portal 打开 privileged intent，并重新 Identify |
| 401 Unauthorized | token 带了 `Bot ` 前缀或已重置 | `bots.json` 存纯 token；适配器加 `Authorization: Bot` |
| 403 Missing Access | Bot 没进频道/没权限 | 邀请 Bot、给 Send Messages / Read Message History |
| 断线重连风暴 | 没按 heartbeat_interval 发心跳 | 实现 Hello → 心跳 → ACK 检测 |
| 附件 400 | 用 JSON 发文件 | 用 `payload_json` + `files[0]` multipart |

## 9. 官方文档

- Gateway：`https://discord.com/developers/docs/events/gateway`
- Gateway v10：`https://discord.com/developers/docs/reference#gateway`
- 创建消息：`https://discord.com/developers/docs/resources/message#create-message`
- Intents：`https://discord.com/developers/docs/topics/gateway#gateway-intents`

## 10. HBot 边界

- Gateway v10：Hello → Identify → 心跳；文本出站；附件 `payload_json + files[0]`。
- `bots.json` 必填 `appId`（Application ID）与 `token`。
- 入站附件目前只保留元数据；出站附件按本地路径读取。
- 群管支持 timeout / kick / 撤回 / 改昵称；`set_admin` / `set_whole_ban` / `set_title` 未接。
- 真实验收至少 `GET /users/@me` + 一条频道消息；loopback 假 Gateway 只证明握手。
