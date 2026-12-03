# OneBot 11（NapCat / LLOneBot / Lagrange）

来源：OneBot 11 标准（`https://github.com/botuniverse/onebot-11`）、`crates/hbot-adapters/src/platforms/onebot/`。日期：2026-12-01。

## 1. 接入方式

HBot 是 **正向 WebSocket 客户端**：连到 OneBot 实现的 WS 服务端，收事件、发动作。

`bots.json`：

```json
{
  "platform": "onebot11",
  "url": "ws://127.0.0.1:3001",
  "token": "可选"
}
```

- `url` 必须是 `ws://` 或 `wss://`；`wss://` 校验证书，不支持自签。
- `token` 非空时握手带 `Authorization: Bearer <token>`，`ws://` / `wss://` 都发。
- 这是正向 WS，不是反向 WS；OneBot 实现要开「WebSocket 服务端」。

## 2. 事件

```json
{
  "time": 1700000000,
  "self_id": 10000,
  "post_type": "message",
  "message_type": "group",
  "sub_type": "normal",
  "message_id": 123,
  "group_id": 30001,
  "user_id": 20001,
  "raw_message": "你好",
  "message": [
    { "type": "text", "data": { "text": "你好" } }
  ],
  "sender": { "user_id": 20001, "nickname": "张三" }
}
```

- `post_type=message` 才是消息；`meta_event` / `notice` / `request` 当前不归一化成消息。
- `message_type=private` → private；`group` → group；`channel` 少见。
- `message` 可能是 CQ 字符串，也可能是消息段数组；适配器两种都吃。
- `message_id` 作为平台 id；缺失/不可解析时用 `fallback_external_id` 合成，**合成 id 不能拿去做引用回复**。

纯文本渲染是有损的：

| 段 | 渲染 |
|---|---|
| `text` | 原文 |
| `at` | `@{qq}`（不是真 @） |
| `image` | `[图片]` |
| `face` | `[表情]` |
| `reply` | 空串；目标在 `reply_to` |
| 其它 | `[{type}]` |

需要 @、图片、引用时读结构化字段 / 原始 `raw`，不要解析 `text`。

## 3. 出站动作

连接上后发 JSON 帧：

```json
{"action":"send_group_msg","params":{"group_id":30001,"message":"pong"},"echo":"1"}
```

```json
{"action":"send_private_msg","params":{"user_id":20001,"message":"pong"},"echo":"2"}
```

- HBot 当前只用 `send_group_msg` / `send_private_msg`；OneBot 标准里的通用 `send_msg` 没有被适配器封装，不要假设它能用。
- 群聊必须 `group_id`；私聊必须 `user_id`；不要混字段。
- `echo` 单调递增，响应按 `echo` 配对；超时/断线由发送队列重试。
- 纯文本 `message` 可以是字符串；带引用/附件时必须用段数组。
- 引用回复：段数组前加 `{"type":"reply","data":{"id":"<平台 message_id>"}}`。
- 附件：本地文件读成 `base64://...`，段类型 `image` 或 `file`；单文件上限 **5 MiB**。`file` 段带 `name`，否则客户端显示一串 id。
- 失败响应 `{"status":"failed","retcode":...}` 要当错误，不要当成功。

## 4. 常见错误

| 现象 | 根因 | 处理 |
|---|---|---|
| 连不上 | 连了反向 WS 端口 / 实现没开 WS 服务端 | 用 OneBot 实现的「正向 WS 服务端」地址 |
| 401/握手失败 | token 不对 | `Authorization: Bearer`；确认实现侧 token 一致 |
| 发不出群消息 | 用了 `user_id` | 群聊用 `group_id`，私聊用 `user_id` |
| 引用回复失败 | 用了合成 `message_id` | 只用真实平台 `message_id`；合成 id 只做幂等 |
| 附件发不出 | 超过 5 MiB / 路径不可读 | 压到 5 MiB 内；确认宿主能读该路径 |
| 重复执行 | 同一 `message_id` 重投 | 框架按 `message_id` 幂等；不要自己再放开 |

## 5. 官方文档

- OneBot 11 标准：`https://github.com/botuniverse/onebot-11`
- 正向 WebSocket：`https://github.com/botuniverse/onebot-11/blob/master/communication/ws.md`
- 消息段：`https://github.com/botuniverse/onebot-11/blob/master/message/segment.md`
- API：`https://github.com/botuniverse/onebot-11/blob/master/api/README.md`

## 6. HBot 边界

- 正向 WS 客户端；心跳看门狗；指数退避 1/2/4…30s ±20%。
- 出站串行队列 + 有界重试；动作名原样透传。
- 文本、引用、图片、文件；附件 `base64://`，5 MiB 上限。
- 真实验收至少一条群消息 + 一条私聊；假网关只证明协议。
