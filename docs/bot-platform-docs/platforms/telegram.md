# Telegram Bot API

来源：Telegram Bot API（`https://core.telegram.org/bots/api`）、`crates/hbot-adapters/src/platforms/telegram/mod.rs`。日期：2026-12-04。

## 1. 接入方式

Telegram 不需要公网回调：HBot 用 `getUpdates` long-poll 入站。

`bots.json`：

```json
{
  "platform": "telegram",
  "token": "123456:ABC-DEF..."
}
```

API 基址默认 `https://api.telegram.org`；所有方法路径为：

```text
https://api.telegram.org/bot<token>/<method>
```

## 2. 入站：getUpdates

```http
GET /bot<token>/getUpdates?timeout=25&allowed_updates=%5B%22message%22%2C%22chat_join_request%22%5D
```

- `timeout=25`：long-poll 最长 25 秒。
- `offset`：上一次成功处理的 `update_id + 1`；处理失败时**不要推进**，否则会丢更新。
- `allowed_updates=["message","chat_join_request"]`：消息 + 入群申请。Telegram 的成员加入/退出是 `message.new_chat_members` / `message.left_chat_member`，仍从 `message` 更新里取。
- 如果 Bot 设置了 webhook，`getUpdates` 会 409；先 `deleteWebhook` 或不要设 webhook。

update 关键形状：

```json
{
  "update_id": 10001,
  "message": {
    "message_id": 11,
    "date": 1700000000,
    "chat": { "id": 1001, "type": "private" },
    "from": { "id": 2002, "is_bot": false },
    "text": "你好",
    "reply_to_message": { "message_id": 10 }
  }
}
```

归一化：

- `chat.type`：`private` → private；`group` / `supergroup` → group；`channel` → channel。
- `externalId` / `platform_message_id` 用 `message.message_id`；`conversationExternalId` 用 `chat.id`。
- 图片：`message.photo[]` 取最大 `file_id`、宽高；文件：`document.file_id` / `file_name` / `file_size`。HBot **只保留元数据，不下载字节**。

入群申请是顶层 update，不在 `message` 里：

```json
{
  "update_id": 10002,
  "chat_join_request": {
    "chat": { "id": -1001, "type": "supergroup" },
    "from": { "id": 2002, "is_bot": false },
    "user_chat_id": 2002,
    "date": 1700000000,
    "invite_link": { "invite_link": "https://t.me/+..." }
  }
}
```

HBot 归一化为 `eventType=join_request`，`conversationExternalId` 用 `chat.id`，`senderId` / `targetId` 用 `from.id`，`replyTo=null`。审批时 `user` 直接填这个数字 `from.id`。

## 3. 群管动作

| 契约动作 | Telegram 方法 | 要点 |
|---|---|---|
| `mute` / `unmute` | `restrictChatMember` | `permissions.can_send_messages=false/true`；`mute` 带 `until_date`（秒） |
| `kick` | `banChatMember` + `unbanChatMember` | 两步；第二步 `only_if_banned=true`，失败不谎报成功 |
| `recall` | `deleteMessage` | `chat_id` + 数字 `message_id` |
| `set_whole_ban` | `setChatPermissions` | `enabled=true` 时发送权限全关 |
| `set_title` | `setChatAdministratorCustomTitle` | 只对管理员；≤16 字符 |
| `approve_join` | `approveChatJoinRequest` | `chat_id` + 申请人 `user_id`；机器人需是群管理员 |
| `reject_join` | `declineChatJoinRequest` | 同上；平台没有拒绝理由字段，带非空 `text` 会在本地拒绝 |

`set_card` / `set_admin` 没有等价能力，返回 `HBOT_GROUP_UNSUPPORTED`。

## 4. 出站：文本

```http
POST /bot<token>/sendMessage
Content-Type: application/json

{
  "chat_id": 1001,
  "text": "pong",
  "reply_to_message_id": 11
}
```

- 文本上限 4096 字符；超长要自己分段，不要依赖平台自动截断。
- `reply_to_message_id` 来自入站 `message_id`；没有真 id 时不要传。
- 错误返回 `{"ok":false,"error_code":429,"parameters":{"retry_after":N}}` 时按 `retry_after` 退避。

## 5. 图片 / 文件

图片：

```http
POST /bot<token>/sendPhoto
Content-Type: multipart/form-data

chat_id=1001
photo=@a.png
caption=可选
reply_to_message_id=11
```

文件：

```http
POST /bot<token>/sendDocument
Content-Type: multipart/form-data

chat_id=1001
document=@a.pdf
caption=可选
```

HBot 适配器用 multipart 上传本地附件（源文件上限 5 MiB），失败按 1/2/4…30 秒退避。入站只保留 `file_id` 等元数据，后续要发回同一文件可用 `file_id`，但 HBot 当前出站接口按本地路径读取附件，不直接把入站 `file_id` 当文件路径。

## 6. 常见错误

| 现象 | 根因 | 处理 |
|---|---|---|
| `409 Conflict: webhook is active` | 设置了 webhook，又调 `getUpdates` | 删除 webhook 或改用 webhook 模式 |
| 重复处理同一条 | offset 没推进/推进错 | 成功后 `offset = update_id + 1`；失败保留 |
| 丢更新 | 处理失败也推进 offset | 只在成功落库/执行后推进 |
| 发不出回复 | `chat_id` 用了 `from.id` | 用 `message.chat.id` |
| 429 | 触发限流 | 读 `parameters.retry_after`，退避后重试 |

## 7. 官方文档

- Bot API：`https://core.telegram.org/bots/api`
- getUpdates：`https://core.telegram.org/bots/api#getupdates`
- sendMessage：`https://core.telegram.org/bots/api#sendmessage`
- sendPhoto：`https://core.telegram.org/bots/api#sendphoto`
- sendDocument：`https://core.telegram.org/bots/api#senddocument`
- approveChatJoinRequest：`https://core.telegram.org/bots/api#approvechatjoinrequest`
- declineChatJoinRequest：`https://core.telegram.org/bots/api#declinechatjoinrequest`

## 8. HBot 边界

- 入站 long-poll，不需要 `port`；`allowed_updates` 为 `message` + `chat_join_request`。
- 文本、图片、文件出站；`reply_to` 转 `reply_to_message_id`。
- 入站媒体只保留 `file_id` / 文件名 / 大小 / 宽高，不下载字节、不落宿主文件；语音/视频/贴纸未结构化。
- 群管支持禁言/解禁、踢人、撤回、全员禁言、头衔、入群通过/拒绝；入群审批只按 chat + user，收到 `requestId` 会本地 `Invalid`（平台没有申请 ID 字段），`set_card` / `set_admin` 未接，拒绝理由平台不支持。
- 真实验收至少 `getMe` + 一条真实消息；loopback 假 API 只证明协议，不证明凭据。入群审批真实验收需要群开启“加入请求”且机器人是管理员。
