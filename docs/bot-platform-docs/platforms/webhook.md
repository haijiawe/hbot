# 通用 Webhook（HBot 自有协议）

来源：`crates/hbot-adapters/src/platforms/webhook/mod.rs`、`crates/hbot-rpc/src/app/runtime/webhook_adapter.rs`。日期：2026-12-01。

这是 **HBot 自己的** HTTP 回调协议，不是飞书/企微那种平台协议。适合自建系统、内部工单、爬虫推送、低代码平台回调。

## 1. 接入方式

`bots.json`：

```json
{
  "platform": "webhook",
  "token": "签名密钥（必填，不能空）",
  "port": 18765,
  "url": "https://your-app.example/hbot-callback"
}
```

- `token`：入站/出站 HMAC 密钥；空串拒绝。
- `port`：本机监听端口；`0` 只建议测试用（系统分配）。
- `url`：出站回调地址；不填只能收、不能发。
- 入站路径默认 `/webhook`。

## 2. 入站

```http
POST /webhook
Content-Type: application/json
X-HBot-Timestamp: 1700000000000
X-HBot-Signature: <hex hmac>
```

签名：

```text
signature = hex(HMAC-SHA256(secret, timestamp + "." + rawBody))
```

- `timestamp` 是毫秒；与本机相差超过 **5 分钟** 拒绝。
- 必须用**原始正文**算签名；先 parse 再 stringify 会变。
- 正文上限 1 MiB；超限 413。

正文：

```json
{
  "id": "evt-1",
  "conversation": { "id": "room-1", "kind": "group", "title": "售后群" },
  "sender": { "id": "user-1", "name": "张三" },
  "text": "在吗",
  "replyTo": null
}
```

- `id` 缺省时用正文 SHA-256 当前幂等键；同一份正文重投只处理一次。
- `conversation.kind`：`private` / `group` / `channel`；缺省 private。
- `replyTo` 进 `reply_to`，出站时回填。
- 成功返回 200；签名错 401；时间窗错 401；路径错 404；方法错 405。

## 3. 出站

有回复时 POST 到 `url`：

```json
{
  "id": "<出站消息 id>",
  "conversation": { "id": "room-1", "kind": "group" },
  "text": "pong",
  "replyTo": "evt-1"
}
```

请求头同样带 `X-HBot-Timestamp` / `X-HBot-Signature`，签名规则一致。接收方要用原始 body 验签。

附件：

```json
{
  "id": "...",
  "conversation": { "id": "room-1", "kind": "group" },
  "text": "看这个",
  "replyTo": null,
  "attachment": {
    "kind": "image",
    "name": "a.png",
    "base64": "iVBORw0KGgo..."
  }
}
```

- 单条正文上限 8 MiB（base64 膨胀后也够 5 MiB 源文件）。
- 源文件仍受 5 MiB 上限约束。
- `url` 为空时 `send` 明确报 `unsupported`，不要静默丢弃。

## 4. 常见错误

| 现象 | 根因 | 处理 |
|---|---|---|
| 401 签名错 | 用 JSON 重排后的 body 算签名 | 用原始 body；`timestamp + "." + rawBody` |
| 401 时间窗 | 本机时钟偏 / 重放 | 校时；5 分钟内重发 |
| 404 | 路径不是 `/webhook` | 对齐监听路径或反代规则 |
| 413 | 正文超过 1 MiB | 拆包/压缩，或改走附件 |
| 发不出 | `url` 为空 | 配 `callbackUrl`；只收不发是合法配置 |
| 重复处理 | 没带 `id` 且正文变化 | 带稳定 `id`；正文相同才会自动幂等 |

## 5. 安全边界

- `token` 只做 HMAC，不放 URL、不写日志。
- 入站时间窗 5 分钟；出站同样带时间戳，接收方也要验。
- 不要把 Webhook 直接暴露在公网而不加反代限流/TLS；HBot 只做签名校验，不做 DDoS 防护。
- 附件 base64 会放大内存，单条 8 MiB 是硬上限。

## 6. HBot 边界

- 入站 HTTP + HMAC；出站 POST + HMAC；文本、图片、文件。
- 只支持 JSON；不解析 form、XML。
- 真实验收至少一条带签名的入站 + 一条出站回调；单独 loopback 只证明签名算法。
