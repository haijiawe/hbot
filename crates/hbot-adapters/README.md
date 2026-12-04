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
| `src/platforms/onebot/normalize.rs` | 事件归一化（群 / 私聊、@、图片占位、入群申请 `flag` / `sub_type`） |
| `src/platforms/qq/` | QQ 官方机器人：`auth`（token 缓存）、`client`、`http`、`normalize`（富媒体事件）、`send`（群/单聊/频道、富媒体、入群申请列表、精确审批、群黑名单增删与查询、群成员列表、入群自动审批策略） |
| `src/platforms/local/mod.rs` | 本地试跑：不联网，`send` 写成 run log 行（`[reply] ` / `[attachment] `） |
| `src/platforms/webhook/mod.rs` | 通用 HTTP 回调：HMAC-SHA256 入站/出站、5 分钟重放窗口、附件 base64 出站 |
| `src/platforms/telegram/mod.rs` | Telegram Bot API long-poll + `sendMessage` + `sendPhoto` / `sendDocument`；入站图片/文件结构化元数据；群管禁言/踢人/撤回/全员禁言/头衔/入群审批 |
| `src/platforms/feishu/mod.rs` | 飞书明文/Encrypt Key 加密事件回调 + `tenant_access_token` + 图片/文件上传与文本/图片/文件出站；群管踢人/撤回/管理员/全员禁言与成员列表 |
| `src/platforms/wecom/mod.rs` | 企业微信 AES-256-CBC 加密回调 + `media/upload` + 文本/图片/文件出站 + `appchat/update` 踢人 + `appchat/get` 成员列表 |
| `src/platforms/dingtalk/mod.rs` | 钉钉 Stream 模式 WS + 单聊 `senderStaffId` / `sessionWebhook` + 文本/图片/文件出站 |
| `src/platforms/discord/mod.rs` | Discord Gateway v10 + 文本出站 + `payload_json + files[0]` 文件出站；群管 timeout / kick / 撤回 / 改昵称 / 成员列表 |
| `src/platforms/attachment.rs` | 出站附件读取（绝对路径、普通文件、读前/读后 5 MiB）与 multipart 构造 |
| `src/platforms/signing.rs` | SHA1/SHA256/HMAC/AES-256-CBC/百分号编码 |
| `src/platforms/common.rs` | 健康状态、JSON POST、文本清洗等共用件 |
| `src/server.rs` | 最小 HTTP/1.1 入站解析（只接受 `Content-Length`） |
| `src/http.rs` | 受限 HTTP：超时、响应大小上限、重定向与协议限制；支持 POST/任意方法与字节正文 |
| `src/normalize.rs` | 平台无关的归一化类型与清洗 |
| `src/error.rs` | `AdapterError`（协议 / 认证 / 限流 / 上限）与到 `HbotError` 的映射 |
| `src/tls.rs` | TLS 根证书与危险配置的拒绝 |

## 九个平台

- **OneBot 11**：WS 长连接 + echo 对应请求；断线无限重连；支持文本、回复与附件（`base64://`）；群管 10 个动作，入群审批走 `set_group_add_request`，必须回传入站事件的 `flag` 与 `sub_type`；群成员列表走 `get_group_member_list`，平台不分页，用十进制 offset 本地切片。
- **QQ 官方**：HTTP + 回调校验；群/单聊文本、主动消息、频道文本、频道图片（multipart `file_image`）、群/单聊富媒体（`/files` 上传 + `msg_type=7`）；入站附件元数据；群管禁言/解禁/踢人/撤回/入群审批/群黑名单增删，入群申请可用 `join_request_list` 分页拉取并用 `join_request_id` 精确审批，拒绝入群可带理由并拉黑；群黑名单可用 `GET member_blacklist` 分页查询（默认 20、最大 100），群黑名单接口是平台内邀能力（未授权 `11253`）；群成员列表走 `GET /v2/groups/{group_openid}/members`（平台只有 `cursor`、没有 `limit`，每次最多 30 条；适配器用 `m:{offset}:{platformCursor}` 本地游标按调用方 `limit` 切片），同样是内邀能力；机器人级入群自动审批策略支持列表 / 创建 / 修改 / 删除 / 执行 / 白名单修改（`join_approval_strategy`，`is_enable` 转 `on`/`off`，执行无请求体）；频道音频/普通文件与频道键盘明确拒绝。
- **local**：给“新建项目就能试跑”用的一档，不联网、不需要账号。
- **webhook**：本机 HTTP 监听，入站/出站同一套 HMAC 签名；附件以 `attachment {kind,name,base64}` 发出，适合自建系统对接。
- **telegram**：long-poll 入站；失败按 1/2/4…30s 退避；`reply_to` 转 `reply_to_message_id`；图片/文件走 `sendPhoto` / `sendDocument` multipart，入站媒体给结构化 `file_id` 元数据；群管支持 `restrictChatMember`、`banChatMember` + `unbanChatMember`、`deleteMessage`、`setChatPermissions`、`setChatAdministratorCustomTitle`、`approveChatJoinRequest` / `declineChatJoinRequest`（拒绝理由平台不支持）；Bot API 没有群成员列表接口，`listMembers` 保持 `Unsupported`。
- **feishu**：明文与 Encrypt Key 加密事件回调；加密时签名密钥和 AES key 都由 Encrypt Key 派生；上传图片/文件后按 `image/file` 发送，支持消息回复端点；群成员列表走 `GET chats/{chat_id}/members`（`page_token` + `has_more`，平台没有角色字段，统一 `unknown`）。
- **wecom**：URL 验证与 XML 消息都用 AES-256-CBC；签名按 `sha1(sort(token,timestamp,nonce,encrypt))`；`media/upload` 后发图片/文件；群管 `kick` 走 `appchat/update` 的 `del_user_list`，成员列表走 `appchat/get`（owner 优先、userlist 去重，平台不分页），只支持本应用创建的群聊。
- **dingtalk**：Stream 模式换 endpoint/ticket 后连 WS，收帧回 ACK；单聊用入站 `senderStaffId` 走 `batchSend`，`reply_to` 走 `sessionWebhook`。
- **discord**：Gateway v10，Hello → Identify → 心跳；文本支持 `message_reference` 引用回复，附件用 `payload_json + files[0]` multipart；群管支持 timeout / kick / 撤回 / 改昵称（`nick`，≤32 字符）；成员列表先反查频道所属 guild，再走 `GET /guilds/{guild_id}/members`（`after` 雪花 ID，满页才续页，需要 `GUILD_MEMBERS` 特权 intent）。

## 边界：能放什么 / 不能放什么

- **能放**：平台协议、传输、重连、鉴权。
- **不能放**：业务编排（`hbot-bot`）、SQL（`hbot-store`）、Agent（`hbot-agent`）。
- 网络授权判据只有一份（`hbot.json` 的 `permissions.http`，在 `hbot-code`）：适配层**不要**再加一条按地址位置的二次拒绝（`AGENTS.md` 坑 48）。六个新平台的端点来自用户自己的 `bots.json`，所以客户端显式允许本机/内网地址（`FetchOptions.allow_private = true`），错误消息不拼 URL。

## 上游与下游

- 上游：`hbot-core`（归一化事件、`AttachmentRef`、base64）。
- 下游：`hbot-rpc`（`runtime/{onebot,qq,local,webhook_adapter,telegram,feishu,wecom,dingtalk,discord}.rs` 实现 `BotAdapter`）、`hbot-cli`、`hbot-parity`。

## 测试

`cargo test -p hbot-adapters`：协议夹具、签名/AES 向量、HTTP server 解析、重连 / 退避行为，以及 `tests/platforms_http.rs` 的 23 个六平台 loopback 集成用例（webhook 真监听 + 签名入站/出站 + base64 附件、Telegram 假 long-poll + multipart 图片、飞书 challenge + 加密回调 + 上传 image_key、企业微信 XML 加密回调 + 上传 media_id + `appchat/update` 踢人、钉钉 Stream 握手 + ACK + 单聊 sender/sessionWebhook + 图片、Discord Gateway 握手 + `payload_json` 文件）。
真实凭据用例在 `tests/platforms_real.rs`（默认 `#[ignore]`）：Telegram getMe、飞书 tenant token、企业微信 gettoken、钉钉 accessToken、Discord users/@me、Webhook 签名 POST；缺环境变量时只打印缺哪个变量并跳过，不会回显密钥。
真网关的用例在 `hbot-parity/tests/parity_14_real_onebot_gateway.rs`（自建 WS 服务端，不需要真账号）。

## 已知限制

- 企业微信应用消息/群聊消息 API 没有消息级原生引用字段；`reply_to` 明确返回 `Unsupported`，不拿模板卡片 `quote_area` 冒充引用。
- 钉钉没有确认消息级原生引用卡片；`reply_to` 走入站缓存的 `sessionWebhook` 做被动回复，没有或过期时明确失败。路由表是进程内内存，重启后首次主动单聊发送会失败，需等用户再发一条消息建立 `senderStaffId` 映射。
- 钉钉附件扩展名受 media upload 限制：图片 jpg/gif/png/bmp，文件 doc/docx/xls/xlsx/ppt/pptx/zip/pdf/rar；其他类型在适配器入口拒绝。
- Telegram 入站媒体只保留 `file_id` / 文件名 / 大小 / 宽高，不下载字节、不落宿主文件；语音/视频/贴纸未结构化。
- 飞书 Encrypt Key 与钉钉单聊只用 loopback 假服务验证，没有真实飞书后台回调、真实钉钉企业账号端到端。
- 六个新平台均未用真实凭据做网络 smoke；`platforms_real.rs` 只证明编译与缺凭据时的跳过路径。
- 钉钉 `media_base` 默认 `https://oapi.dingtalk.com`；`bots.json` 的 `apiBase` 只覆盖 v1 API 根，自定义 OAPI 代理需在适配器配置里显式改 `media_base`。
