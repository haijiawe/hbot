# 飞书（Feishu / Lark）

来源：飞书开放平台文档（`https://open.feishu.cn/document/`）、`crates/hbot-adapters/src/platforms/feishu/mod.rs`。日期：2026-12-01。

## 1. 接入方式

飞书是**公网 HTTP 回调**，不是长连接。需要：

- 公网可达的 `https://` 回调地址（反代到 HBot 的 `port` + `path`，默认 `/feishu/events`）
- 应用 `AppID` / `AppSecret`
- 事件订阅 `Verification Token`
- 可选 `Encrypt Key`（启用加密回调）

`bots.json`：

```json
{
  "platform": "feishu",
  "appId": "cli_xxx",
  "clientSecret": "应用 AppSecret",
  "token": "Verification Token",
  "port": 8081,
  "path": "/feishu/events",
  "encryptKey": "可选"
}
```

## 2. URL 验证

飞书配置回调地址时会先发：

```json
{
  "type": "url_verification",
  "token": "<Verification Token>",
  "challenge": "<随机串>"
}
```

处理：校验 `token` 后，原样返回：

```json
{"challenge":"<同一个随机串>"}
```

不要返回 200 空 body，也不要把 challenge 包在 `data` 里。

## 3. 签名与加密

明文回调请求头：

- `X-Lark-Request-Timestamp`
- `X-Lark-Request-Nonce`
- `X-Lark-Signature = sha256(timestamp + nonce + verificationToken + rawBody)`

时间戳与本机相差超过 5 分钟拒绝（重放窗口）。签名必须用**原始 body** 计算，不要先 `JSON.parse` 再 `JSON.stringify`。

启用 `Encrypt Key` 后：

- body 变成 `{"encrypt":"<base64>"}`；
- 解密：`AES-256-CBC`，key = `SHA256(encryptKey)`，明文 = `iv(16B) || ciphertext`；
- 解密后再校验内层 `token`；
- 签名密钥同时切换为 `Encrypt Key`：`sha256(timestamp + nonce + encryptKey + rawBody)`。

坏密文、缺签名、token 不匹配都应 4xx，不要把密文当 JSON 猜。

## 4. 事件

飞书事件是 `schema = 2.0`：

```json
{
  "schema": "2.0",
  "header": {
    "event_id": "evt_xxx",
    "event_type": "im.message.receive_v1",
    "create_time": "1700000000000",
    "token": "..."
  },
  "event": {
    "sender": {
      "sender_id": { "open_id": "ou_xxx", "union_id": "...", "user_id": "..." },
      "sender_type": "user"
    },
    "message": {
      "message_id": "om_xxx",
      "chat_id": "oc_xxx",
      "chat_type": "p2p",
      "message_type": "text",
      "content": "{\"text\":\"你好\"}",
      "create_time": "1700000000000"
    }
  }
}
```

归一化：

- 私聊会话 id 用 `open_id`；群聊用 `chat_id`。
- `chat_type`：`p2p` → `private`；`group` / `topic_group` → `group`。
- `message.content` 是**JSON 字符串**，文本要再 parse 一次取 `.text`；图片/文件是 `image_key` / `file_key`。
- `message_id` 作为 `externalId` / 被动回复 id。

## 5. 发消息

取 token：

```http
POST https://open.feishu.cn/open-apis/auth/v3/tenant_access_token/internal
Content-Type: application/json

{"app_id":"cli_xxx","app_secret":"..."}
```

返回 `tenant_access_token` + `expire`（秒）。缓存到过期前 60 秒。

新消息：

```http
POST /open-apis/im/v1/messages?receive_id_type=open_id
Authorization: Bearer <YOUR_BEARER_TOKEN>
Content-Type: application/json

{
  "receive_id": "ou_xxx",
  "msg_type": "text",
  "content": "{\"text\":\"pong\"}"
}
```

群聊把 `receive_id_type` 换成 `chat_id`，`receive_id` 用 `oc_xxx`。

回复：

```http
POST /open-apis/im/v1/messages/{message_id}/reply
Authorization: Bearer <YOUR_BEARER_TOKEN>

{"msg_type":"text","content":"{\"text\":\"pong\"}"}
```

注意 `content` 是**字符串化的 JSON**，不是对象。

## 6. 图片 / 文件

图片：

```http
POST /open-apis/im/v1/images
Authorization: Bearer <YOUR_BEARER_TOKEN>
Content-Type: multipart/form-data

image_type=message
image=@a.png
```

返回 `data.image_key`。发送时：

```json
{"msg_type":"image","content":"{\"image_key\":\"img_xxx\"}"}
```

文件：

```http
POST /open-apis/im/v1/files
```

字段：`file_type`（如 `stream`）、`file_name`、`file`。返回 `data.file_key`，发送 `msg_type=file`，content `{"file_key":"file_xxx"}`。

## 7. 常见错误

| 现象 | 根因 | 处理 |
|---|---|---|
| 回调验证失败 | 没回 `challenge`，或 token 不匹配 | 先处理 `url_verification`；原样返回 challenge |
| 签名 4xx | 用 JSON 重排后的 body 算签名 | 用原始 body；时间窗 5 分钟 |
| 加密回调解不开 | 把 `Encrypt Key` 当 AES key 直接用 | key = `SHA256(encryptKey)`；IV 取密文前 16B |
| 发消息 400 | `content` 传了对象 | `content` 必须是字符串化 JSON |
| 群聊发不出 | `receive_id_type` 用了 `open_id` | 群聊用 `chat_id` |
| 图片/文件 400 | 没先上传拿 key | 先 `im/v1/images` / `im/v1/files` |

## 8. 官方文档

- 事件订阅：`https://open.feishu.cn/document/server-docs/event-subscription-guide/event-subscription-configure-/request-url-configuration-case`
- 发送消息：`https://open.feishu.cn/document/server-docs/im-v1/message/create`
- 回复消息：`https://open.feishu.cn/document/server-docs/im-v1/message/reply`
- 上传图片：`https://open.feishu.cn/document/server-docs/im-v1/image/create`
- 上传文件：`https://open.feishu.cn/document/server-docs/im-v1/file/create`

## 9. HBot 边界

- 适配器默认路径 `/feishu/events`，`port` 必填。
- 支持明文与 Encrypt Key 加密；加密时签名 key 切到 Encrypt Key。
- 出站文本/图片/文件；`reply_to` 走 `/messages/{id}/reply`。
- 没有真实飞书后台回调的自动化用例时，至少用 loopback 假服务验证 challenge、签名、解密、上传、发送链路；真实凭据 smoke 不能省。
