# hbot-adapters

> 平台适配器与受限 IO：OneBot 11、QQ 官方机器人、本地试跑、通用 Webhook、Telegram、飞书、企业微信、钉钉、Discord，加一个受限 HTTP 客户端。

## 概述

只做**协议翻译与传输**：把平台事件归一化成 `NormalizedInbound`，把出站消息编码成平台形状。业务编排（supervisor、队列、落库）在 `hbot-bot`。

## 目录

- [关键文件](#关键文件)
- [九个平台](#九个平台)
- [边界：能放什么 / 不能放什么](#边界能放什么--不能放什么)
- [上游与下游](#上游与下游)
- [测试](#测试)
- [已知限制](#已知限制)

## 关键文件

| 文件 | 做什么 |
|---|---|
| `src/platforms/onebot/client.rs` | OneBot 11 的 WS 客户端：连接、echo 匹配、重连退避、收发 API |
| `src/platforms/onebot/message.rs` | 消息段构造：文本 / 回复 / **附件**（`base64://` 段，5 MiB 上限） |
| `src/platforms/onebot/normalize.rs` | 事件归一化（群 / 私聊、@、图片占位） |
| `src/platforms/qq/` | QQ 官方机器人：`auth`（token 缓存）、`client`、`http`、`normalize`（富媒体事件）、`send` |
| `src/platforms/local/mod.rs` | 本地试跑：不联网，`send` 写成 run log 行（`[reply] ` / `[attachment] `） |
| `src/platforms/webhook/mod.rs` | 通用 HTTP 回调：HMAC-SHA256 入站/出站、5 分钟重放窗口 |
| `src/platforms/telegram/mod.rs` | Telegram Bot API long-poll + `sendMessage` |
| `src/platforms/feishu/mod.rs` | 飞书明文事件回调 + `tenant_access_token` + 文本出站 |
| `src/platforms/wecom/mod.rs` | 企业微信 AES-256-CBC 加密回调 + 文本出站 |
| `src/platforms/dingtalk/mod.rs` | 钉钉 Stream 模式 WS + 文本出站 |
| `src/platforms/discord/mod.rs` | Discord Gateway v10 + 文本出站 |
| `src/platforms/signing.rs` | SHA1/SHA256/HMAC/AES-256-CBC/百分号编码 |
| `src/platforms/common.rs` | 健康状态、JSON POST、文本清洗等共用件 |
| `src/server.rs` | 最小 HTTP/1.1 入站解析（只接受 `Content-Length`） |
| `src/http.rs` | 受限 HTTP：超时、响应大小上限、重定向与协议限制；支持 POST/任意方法与字节正文 |
| `src/normalize.rs` | 平台无关的归一化类型与清洗 |
| `src/error.rs` | `AdapterError`（协议 / 认证 / 限流 / 上限）与到 `HbotError` 的映射 |
| `src/tls.rs` | TLS 根证书与危险配置的拒绝 |

## 九个平台

- **OneBot 11**：WS 长连接 + echo 对应请求；断线无限重连；支持文本、回复与附件（`base64://`）。
- **QQ 官方**：HTTP + 回调校验；没有媒体上传接口，附件出站只在 OneBot 与 local 上成立。
- **local**：给“新建项目就能试跑”用的一档，不联网、不需要账号。
- **webhook**：本机 HTTP 监听，入站/出站同一套 HMAC 签名；适合自建系统对接。
- **telegram**：long-poll 入站；失败按 1/2/4…30s 退避；`reply_to` 转 `reply_to_message_id`。
- **feishu**：明文事件回调；签名按 verification token；加密回调明确拒绝，不猜密文。
- **wecom**：URL 验证与 XML 消息都用 AES-256-CBC；签名按 `sha1(sort(token,timestamp,nonce,encrypt))`。
- **dingtalk**：Stream 模式换 endpoint/ticket 后连 WS，收帧回 ACK。
- **discord**：Gateway v10，Hello → Identify → 心跳；支持 `message_reference` 引用回复。

## 边界：能放什么 / 不能放什么

- **能放**：平台协议、传输、重连、鉴权。
- **不能放**：业务编排（`hbot-bot`）、SQL（`hbot-store`）、Agent（`hbot-agent`）。
- 网络授权判据只有一份（`hbot.json` 的 `permissions.http`，在 `hbot-code`）：适配层**不要**再加一条按地址位置的二次拒绝（`AGENTS.md` 坑 48）。六个新平台的端点来自用户自己的 `bots.json`，所以客户端显式允许本机/内网地址（`FetchOptions.allow_private = true`），错误消息不拼 URL。

## 上游与下游

- 上游：`hbot-core`（归一化事件、`AttachmentRef`、base64）。
- 下游：`hbot-rpc`（`runtime/{onebot,qq,local,webhook_adapter,telegram,feishu,wecom,dingtalk,discord}.rs` 实现 `BotAdapter`）、`hbot-cli`、`hbot-parity`。

## 测试

`cargo test -p hbot-adapters`：协议夹具、签名/AES 向量、HTTP server 解析、重连 / 退避行为，以及 `tests/platforms_http.rs` 的六平台 loopback 集成测试（webhook 真监听 + 签名入站/出站、Telegram 假 long-poll、飞书 challenge、企业微信 XML 加密回调、钉钉 Stream 握手 + ACK、Discord Gateway 握手）。
真网关的用例在 `hbot-parity/tests/parity_14_real_onebot_gateway.rs`（自建 WS 服务端，不需要真账号）。

## 已知限制

- 六个新平台（webhook / telegram / feishu / wecom / dingtalk / discord）**只发文本**；附件发送显式返回 `Unsupported`，不静默丢附件。
- 飞书加密回调未实现：后台开启 Encrypt Key 会 400。
- 企业微信与钉钉不支持引用回复（出站带 `reply_to` 会明确报错）。
- Telegram 图片/文件入站只取 caption 文本，不是完整媒体处理。
- 六个新平台均未用真实凭据做网络 smoke；集成测试只覆盖假服务端的协议路径。
