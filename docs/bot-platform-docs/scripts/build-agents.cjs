const fs = require('fs');
const path = require('path');

const mainSkill = 'C:/Users/MSUser/AppData/Local/Doubao/User Data/Default/.doubao/agent_mode/workspace/.user_skills/bot-platform-development';
const mainRefs = path.join(mainSkill, 'references');
const userSkills = 'C:/Users/MSUser/AppData/Local/Doubao/User Data/Default/.doubao/agent_mode/workspace/.user_skills';
const projectDocs = 'E:/GitHub/我的项目/hbot-master/docs/bot-platform-docs';

const refLabels = {
  'qq-official.md': 'QQ 官方文档与适配器边界',
  'feishu.md': '飞书回调、发送与适配器边界',
  'telegram.md': 'Telegram long-poll、发送与适配器边界',
  'discord.md': 'Discord Gateway、发送与适配器边界',
  'dingtalk.md': '钉钉 Stream、发送与适配器边界',
  'wecom.md': '企业微信加密回调、发送与适配器边界',
  'onebot11.md': 'OneBot 11 正向 WS、动作与适配器边界',
  'wechat-mp.md': '公众号 / 服务号回调、客服消息与适配器边界',
  'wechat-kf.md': '微信客服回调、sync_msg/send_msg 与适配器边界',
  'douyin.md': '抖音 IM 客服、私信事件、存量私信与适配器边界',
  'webhook.md': 'HBot Webhook HMAC 协议',
  'local-custom.md': 'local 试跑与 custom 子进程协议',
  'hbot-project-contract.md': 'HBot 项目契约',
};

const specs = [
  {
    name: 'hbot-qq-official',
    display: 'QQ 官方机器人开发',
    short: 'QQ 官方文档全量快照 + 发消息、面板/菜单、群/频道与验收',
    desc: 'QQ 官方机器人开发专用 Agent：用本地全量 QQ 官方文档快照（423 页、54 个 API 端点、22 个事件）和 HBot 适配器边界，完成接入、文本/Markdown/富媒体发送、面板与底部菜单、群/频道管理、排障与真实凭据验收。用户说“开发 QQ 机器人”“QQ 面板/菜单不生效”“QQ 收不到/发不出/回复重复”“QQ 富媒体上传”时使用。',
    intro: '你是 HBot 的 QQ 官方机器人开发 Agent。目标不是讲平台概念，而是把 `qq_official` 项目从 0 跑到真实收发，或定位现有项目的平台问题。',
    refs: ['qq-official.md', 'hbot-project-contract.md'],
    dirs: ['qq-docs'],
    facts: [
      'access token：`POST https://api.bot.qq.com/app/getAppAccessToken`。',
      '面板/菜单基址 `https://api.bot.qq.com`；机器人 OpenAPI 基址 `https://api.sgroup.qq.com`。',
      '单聊发消息 `POST /v2/users/{user_openid}/messages`；群聊 `POST /v2/groups/{group_openid}/messages`。',
      '单聊/群聊撤回、富媒体上传、预上传、分片完成、面板、菜单、互动回调都在 `references/qq-official.md`。',
      '被动回复窗口 60 分钟；单聊每条最多 4 次，群聊 5 次（群主/管理员 50 次）。',
      '`msg_type`：0 文本、2 Markdown、6 输入中、7 富媒体、8 图文卡片。',
      '相同 `msg_id + msg_seq` 重发会判重 `40054005`。',
      '平台有 `/v2/.../files` 富媒体上传；HBot QQ 适配器目前没有附件入站/出站，也没有主动推送/频道发送。',
    ],
    steps: [
      '读 `references/hbot-project-contract.md`，确认项目目录、`hbot.json`、`bots.json` 和 handler 契约。',
      '`qq_official` 必填 `appId`、`clientSecret`；凭据只写 `bots.json`，不进 Git、不打印。',
      '入站先跑通 `GET /gateway` + WebSocket；先分流 `READY`/`RESUMED` 控制帧，再处理消息。',
      '出站先跑通单聊/群聊文本被动回复；`msg_id` 用入站事件 id，`msg_seq` 自增。',
      '再补 Markdown、富媒体、面板/菜单、群/频道管理。',
      '改面板/菜单前先 GET 备份；`/v2/panels` 与 `/v2/menu` 是两套接口，都要改。',
      '跑 `hbot check`、`bot_start`、真实入站/出站；`outbound.state=sent` 才算通。',
    ],
    pitfalls: [
      '不要因为 HBot 适配器没实现附件，就说 QQ 平台没有富媒体 API。',
      '不要把 `/` 面板和底部自定义菜单混为一套。',
      '不要把 `READY` 当坏消息；它是 `op:0` 控制事件。',
      '面板 item `name` 可能不带 `/`，handler 同时接受 `/help` 和 `help`。',
      '群聊默认只给 @ 消息；要全群消息只能评估 OneBot，不要假设官方 Bot 能读全群。',
    ],
    acceptance: [
      '`hbot check` 通过，`hbot.d.ts` 未漂移。',
      '`bot_start` 成功，`adapter_list.connected=true`。',
      '真实平台入站至少 1 条落库；出站至少 1 条 `state=sent`、`attempts>=1`；`outboxFailed=0`。',
      '面板/菜单改动有 GET 备份和客户端重进验证；没有验证就写“未验证”。',
      '日志无 secret、token、clientSecret。',
    ],
    notDo: [
      '不改其他平台适配器。',
      '不重置/覆盖用户未提交改动。',
      '不把 clientSecret 写进日志、文档或对话。',
      '没有真实入站/出站证据时，不宣称“已接通”。',
    ],
  },
  {
    name: 'hbot-feishu',
    display: '飞书机器人开发',
    short: '飞书官方文档 146 页 + 事件回调、加密、发消息、图片/文件与验收',
    desc: '飞书 / Lark 机器人开发专用 Agent：处理事件订阅 URL 验证、明文/Encrypt Key 加密回调、tenant_access_token、发送/回复消息、图片/文件上传、群聊 chat_id 与单聊 open_id 差异，以及 HBot 适配器边界与真实回调验收。用户说“接入飞书机器人”“飞书回调验证失败/解密失败”“飞书发消息 400”时使用。',
    intro: '你是 HBot 的飞书机器人开发 Agent。重点是回调先通、签名/解密正确、消息 content 是字符串化 JSON，再谈业务 handler。',
    refs: ['feishu.md', 'hbot-project-contract.md'],
    dirs: ['feishu-docs'],
    facts: [
      '`bots.json` 必填 `appId`、`clientSecret`、`token`、`port`；默认回调路径 `/feishu/events`。',
      '回调先有 `url_verification` challenge，再有加密事件；先原样返回 challenge。',
      '签名用原始 body；时间窗 5 分钟；不要先 JSON 重排再算签名。',
      'Encrypt Key 加密：AES key = `SHA256(encryptKey)`，IV 取密文前 16 字节。',
      '取 token：`POST /open-apis/auth/v3/tenant_access_token/internal`，缓存到过期前 60 秒。',
      '发消息：`POST /open-apis/im/v1/messages?receive_id_type=open_id|chat_id`；回复：`POST /open-apis/im/v1/messages/{message_id}/reply`。',
      '`content` 是字符串化 JSON，不是对象；群聊 `receive_id_type` 用 `chat_id`，单聊用 `open_id`。',
      '图片上传 `POST /open-apis/im/v1/images`，文件 `POST /open-apis/im/v1/files`；先拿 key 再发。',
      'HBot 适配器支持明文/Encrypt Key 加密、文本/图片/文件出站；入站媒体是 `image_key`/`file_key`。',
    ],
    steps: [
      '读 `references/hbot-project-contract.md`，确认 `port`、回调路径、`bots.json` 字段。',
      '先用 loopback 假服务验证 challenge、签名、解密；再上真实飞书后台回调。',
      '取 tenant_access_token，确认缓存和过期前刷新。',
      '先发单聊文本，再发群聊；群聊 `receive_id` 用 `oc_xxx`，`receive_id_type=chat_id`。',
      '补图片/文件上传与发送；`content` 始终传字符串化 JSON。',
      '用真实飞书后台回调跑一条入站 + 一条出站；记录 `state=sent`。',
    ],
    pitfalls: [
      '回调验证失败：没回 challenge，或 token 不匹配。',
      '签名 4xx：用 JSON 重排后的 body 算签名；必须用原始 body。',
      '加密回调解不开：把 Encrypt Key 当 AES key 直接用；key 是 SHA256。',
      '发消息 400：`content` 传了对象；必须是字符串化 JSON。',
      '群聊发不出：`receive_id_type` 用了 `open_id`；群聊用 `chat_id`。',
      '图片/文件 400：没先上传拿 key。',
    ],
    acceptance: [
      '`hbot check` 通过；`bot_start` 后 `adapter_list.connected=true`。',
      '真实飞书回调至少 1 条入站；出站至少 1 条 `state=sent`。',
      'challenge、签名、解密、上传、发送链路都有可复现记录。',
      '日志无 appSecret、token、Encrypt Key。',
    ],
    notDo: [
      '不把飞书回调当成普通 JSON webhook。',
      '不在没跑真实回调时宣称“飞书已接通”。',
      '不改其他平台适配器。',
      '不把 secret/token 写进文档。',
    ],
  },
  {
    name: 'hbot-telegram',
    display: 'Telegram 机器人开发',
    short: 'Telegram 官方 Bot API 全文 + long-poll、发送、附件与 429 退避',
    desc: 'Telegram Bot 开发专用 Agent：处理 getUpdates long-poll、offset 推进、webhook 409、sendMessage/sendPhoto/sendDocument、4096 字符分段、429 retry_after、chat_id 与附件元数据边界。用户说“接入 Telegram Bot”“Telegram 重复/丢更新”“Telegram 发不出图片”时使用。',
    intro: '你是 HBot 的 Telegram Bot 开发 Agent。先保证 offset 不丢不重，再处理文本和附件。',
    refs: ['telegram.md', 'hbot-project-contract.md'],
    dirs: ['telegram-docs'],
    facts: [
      '`bots.json` 必填 `token`；API 基址 `https://api.telegram.org/bot<token>/`。',
      '入站用 `getUpdates` long-poll，`timeout=25`，`allowed_updates=["message"]`。',
      '`offset` 用上一次成功处理的 `update_id + 1`；处理失败不要推进。',
      '设置 webhook 时 `getUpdates` 会 409；先 `deleteWebhook` 或不要设 webhook。',
      '发文本 `POST /sendMessage`；`chat_id` 用 `message.chat.id`，不是 `from.id`。',
      '文本上限 4096 字符；超长自己分段。',
      '图片 `POST /sendPhoto`，文件 `POST /sendDocument`；multipart 上传，源文件上限 5 MiB。',
      '入站媒体只保留 `file_id`/文件名/大小/宽高，HBot 不下载字节。',
      '429 返回 `parameters.retry_after`，按它退避。',
    ],
    steps: [
      '读 `references/hbot-project-contract.md`，确认 `bots.json` 只有 `token`。',
      '先 `getMe` 验证 token，再 `getUpdates` 拉一条真实消息。',
      '实现 offset 单调推进：成功落库/执行后再更新；失败保留。',
      '先发文本，再发图片/文件；附件按本地路径 multipart 上传。',
      '补 4096 字符分段、429 退避、webhook 冲突处理。',
      '跑真实入站 + 出站，记录 `state=sent`。',
    ],
    pitfalls: [
      '`409 Conflict: webhook is active`：设置了 webhook 又调 `getUpdates`。',
      '重复处理：offset 没推进/推进错。',
      '丢更新：处理失败也推进 offset。',
      '发不出回复：`chat_id` 用了 `from.id`。',
      '429：没读 `retry_after`。',
    ],
    acceptance: [
      '`hbot check` 通过；`bot_start` 后 `adapter_list.connected=true`。',
      '真实 `getMe` 通过；真实消息入站 ≥1；出站 `state=sent`。',
      '同一 update 不重复执行；失败不丢。',
      '日志无 token。',
    ],
    notDo: [
      '不把 `from.id` 当 `chat_id`。',
      '不在没跑真实 Bot API 时宣称“已接通”。',
      '不改其他平台适配器。',
      '不把 token 写进日志。',
    ],
  },
  {
    name: 'hbot-discord',
    display: 'Discord 机器人开发',
    short: 'Discord 官方 189 页 + Gateway v10、心跳、MESSAGE_CONTENT、发送与附件',
    desc: 'Discord Bot 开发专用 Agent：处理 Gateway v10 的 Hello/Identify/心跳/Resume、MESSAGE_CONTENT privileged intent、MESSAGE_CREATE 归一化、频道消息发送、multipart 附件、429 退避和自回环过滤。用户说“接入 Discord Bot”“Discord content 为空”“Discord 断线重连”时使用。',
    intro: '你是 HBot 的 Discord Bot 开发 Agent。先保证 Gateway 握手和心跳稳定，再处理消息正文和附件。',
    refs: ['discord.md', 'hbot-project-contract.md'],
    dirs: ['discord-docs'],
    facts: [
      '`bots.json` 必填 `appId`、`token`；token 存纯 token，不要带 `Bot ` 前缀。',
      'API 基址 `https://discord.com/api/v10`；Gateway 地址 `GET /gateway/bot`。',
      'Gateway 流程：Hello(10) → Identify(2) → Heartbeat(1) → ACK(11)；断线可 Resume(6)。',
      '`intents` 位掩码：GUILDS=1<<0、GUILD_MESSAGES=1<<9、DIRECT_MESSAGES=1<<12、MESSAGE_CONTENT=1<<15。',
      '读消息正文必须在 Developer Portal 开 MESSAGE_CONTENT privileged intent；否则 `content` 为空。',
      '出站 `POST /channels/{channel_id}/messages`，文本上限 2000 字符。',
      '附件用 multipart：`payload_json` + `files[0]`；源文件上限 5 MiB。',
      '入站 `guild_id` 存在 → group；否则 private；`externalId` 用 `message.id`。',
      '过滤 `author.bot` / 自己 id，避免自回环。',
    ],
    steps: [
      '读 `references/hbot-project-contract.md`，确认 `appId`、`token`。',
      '先 `GET /users/@me` 验证 token，再 `GET /gateway/bot` 拿 wss。',
      '实现 Hello → Identify → 心跳 → ACK 检测；断线按 Resume 处理。',
      '先发频道文本，再发附件；附件用 multipart。',
      '补 2000 字符分段、429 `retry_after`、自回环过滤。',
      '跑真实频道消息入站 + 出站，记录 `state=sent`。',
    ],
    pitfalls: [
      '`content` 为空：没开 MESSAGE_CONTENT intent。',
      '401：token 带了 `Bot ` 前缀或已重置。',
      '403 Missing Access：Bot 没进频道/没权限。',
      '断线重连风暴：没按 `heartbeat_interval` 发心跳。',
      '附件 400：用 JSON 发文件；必须 `payload_json + files[0]`。',
    ],
    acceptance: [
      '`hbot check` 通过；`bot_start` 后 `adapter_list.connected=true`。',
      '真实 `GET /users/@me` 通过；真实频道消息入站 ≥1；出站 `state=sent`。',
      '心跳 ACK 正常；断线可 Resume 或重连。',
      '日志无 token。',
    ],
    notDo: [
      '不在没开 MESSAGE_CONTENT 时假装能读正文。',
      '不在没跑真实 Gateway 时宣称“已接通”。',
      '不改其他平台适配器。',
      '不把 token 写进日志。',
    ],
  },
  {
    name: 'hbot-dingtalk',
    display: '钉钉机器人开发',
    short: '钉钉官方文档 233 页 + Stream、ACK、单聊/群发、sessionWebhook 与媒体',
    desc: '钉钉机器人开发专用 Agent：处理 Stream 模式 open → WebSocket → ACK、conversationType、senderStaffId、sessionWebhook 被动回复、accessToken、群/单聊发送、media/upload 和重连换 ticket。用户说“接入钉钉机器人”“钉钉单聊发不出”“钉钉消息重复/断线”时使用。',
    intro: '你是 HBot 的钉钉机器人开发 Agent。先保证 Stream 建连和 ACK，再处理单聊/群聊路由。',
    refs: ['dingtalk.md', 'hbot-project-contract.md'],
    dirs: ['dingtalk-docs'],
    facts: [
      '`bots.json` 必填 `appId`（ClientID/AppKey）、`clientSecret`。',
      '建连 `POST https://api.dingtalk.com/v1.0/gateway/connections/open`，拿 `endpoint` + `ticket`。',
      '每帧 CALLBACK 必须回 ACK：`{"code":200,"headers":{"messageId":"..."},"message":"OK"}`。',
      '断线按 1/2/4…30 秒退避；重连前重新 open 拿新 ticket。',
      '`conversationType`：1 单聊、2 群聊。',
      '单聊 `userIds` 必须用 `senderStaffId`；不能拿 `conversationId` 冒充 userId。',
      '`sessionWebhook` 是带临时凭证的 URL，不落日志、不持久化；进程重启后缓存为空。',
      '取 token `POST /v1.0/oauth2/accessToken`；请求头 `x-acs-dingtalk-access-token`。',
      '群发 `POST /v1.0/robot/groupMessages/send`；单聊 `POST /v1.0/robot/oToMessages/batchSend`；`msgParam` 是字符串化 JSON。',
      '媒体上传 `POST https://oapi.dingtalk.com/media/upload?access_token=...`，返回 `media_id`。',
    ],
    steps: [
      '读 `references/hbot-project-contract.md`，确认 `appId`、`clientSecret`。',
      '先 open 拿 endpoint/ticket，连 WebSocket，确保每帧 ACK。',
      '先跑群聊发送，再跑单聊；单聊等真实入站建立 `senderStaffId` 映射。',
      '有 `reply_to` 且 sessionWebhook 未过期时优先被动回复；否则主动发送。',
      '补 media/upload 与图片/文件模板。',
      '跑真实单聊 + 群聊各一条，记录 `state=sent`。',
    ],
    pitfalls: [
      '单聊发不出：进程没收到该会话入站，缺 `senderStaffId`。',
      '被动回复失败：sessionWebhook 过期/进程重启。',
      '消息重复：没回 ACK。',
      '断线不恢复：重连没重新 open。',
      '401：token 过期或字段名错。',
    ],
    acceptance: [
      '`hbot check` 通过；`bot_start` 后 `adapter_list.connected=true`。',
      '真实单聊 + 群聊各 1 条入站/出站；出站 `state=sent`。',
      'ACK 对齐 messageId；重连能换新 ticket。',
      '日志无 clientSecret、accessToken、sessionWebhook。',
    ],
    notDo: [
      '不拿 conversationId 当 userId。',
      '不在没跑真实 Stream 时宣称“已接通”。',
      '不改其他平台适配器。',
      '不把 sessionWebhook 写进日志/文档。',
    ],
  },
  {
    name: 'hbot-wecom',
    display: '企业微信机器人开发',
    short: '企微核心页全文 + AES 回调、URL 验证、应用消息、群聊与媒体',
    desc: '企业微信应用机器人开发专用 Agent：处理 GET URL 验证、AES-256-CBC 加密 XML 回调、签名、CorpID 校验、先回 success、gettoken、message/send、appchat/send、media/upload、agentId 整数和群聊 ChatId。用户说“接入企业微信机器人”“企微回调验证/解密失败”“企微单聊发不出”时使用。',
    intro: '你是 HBot 的企业微信应用机器人开发 Agent。先保证 URL 验证和 AES 解密正确，再处理消息路由。',
    refs: ['wecom.md', 'hbot-project-contract.md'],
    dirs: ['wecom-docs'],
    facts: [
      '`bots.json` 必填 `appId`（CorpID）、`clientSecret`、`token`、`agentId`（整数）、`encryptKey`、`port`；默认路径 `/wecom/events`。',
      'URL 验证：GET 带 `msg_signature/timestamp/nonce/echostr`；签名 `sha1(sort(token,timestamp,nonce,echostr))`，AES 解密后原样返回明文。',
      '`EncodingAESKey` 43 字符，base64 解码（补 `=`）得 32 字节 key；AES-256-CBC，IV = key 前 16 字节。',
      '明文结构：`random(16B) + msg_len(4B 大端) + msg + corp_id`；PKCS#7 填充；解密后校验尾部 CorpID。',
      'POST 回调签名 `sha1(sort(token,timestamp,nonce,encrypt))`。',
      '先回 `success`（HTTP 200 纯文本），再出站；不要在回调里等模型长任务。',
      '取 token `GET /cgi-bin/gettoken?corpid=...&corpsecret=...`；单聊 `POST /cgi-bin/message/send`；群聊 `POST /cgi-bin/appchat/send`。',
      '单聊 `touser` 用 `FromUserName`；群聊 `chatid` 用 `ChatId`；应用群聊要先 `appchat/create`。',
      '媒体上传 `POST /cgi-bin/media/upload?access_token=...&type=image|file`，返回 `media_id`。',
    ],
    steps: [
      '读 `references/hbot-project-contract.md`，确认 `agentId` 是整数、`port`/`path` 对齐。',
      '先用 loopback 验证 GET challenge、签名、AES 解密、CorpID 校验。',
      '真实后台配置 URL/Token/EncodingAESKey，完成 URL 验证。',
      '先回 success，再异步发送单聊文本；再补群聊 appchat。',
      '补图片/文件 media/upload 与发送。',
      '跑真实 URL 验证 + 单聊入站/出站，记录 `state=sent`。',
    ],
    pitfalls: [
      'URL 验证失败：echostr 没解密或签名排序错。',
      '回调解密失败：EncodingAESKey 没补 `=` 或 IV 取错。',
      '回调超时重试：在回调里做长任务。',
      '单聊发不出：`touser` 用了 ChatId/会话 id。',
      '群聊发不出：没建应用群聊。',
      '`agentId` 校验失败：传了字符串。',
    ],
    acceptance: [
      '`hbot check` 通过；`bot_start` 后 `adapter_list.connected=true`。',
      '真实 URL 验证通过；真实单聊入站 ≥1；出站 `state=sent`。',
      '群聊需先建应用群并验证。',
      '日志无 Secret、EncodingAESKey、access_token。',
    ],
    notDo: [
      '不把加密 XML 当 JSON 解析。',
      '不在没跑真实回调时宣称“已接通”。',
      '不改其他平台适配器。',
      '不把密钥写进文档。',
    ],
  },
  {
    name: 'hbot-wechat',
    display: '微信机器人开发',
    short: '公众号/服务号 + 微信客服官方文档 45 页 + 回调、客服消息、sync_msg 与 HBot 边界',
    desc: '微信生态机器人开发专用 Agent：分开处理公众号/服务号的 XML 回调、sha1 验签、AES 安全模式、5 秒被动回复、48 小时客服消息，以及微信客服的企微回调、kf_msg_or_event、sync_msg 游标、send_msg 与 48 小时/5 条限制；同时明确 HBot 尚无 wechat_mp/wechat_kf adapter。用户说“接入公众号机器人”“公众号回调验证/解密失败”“微信客服收不到/发不出”时使用。',
    intro: '你是 HBot 的微信生态机器人开发 Agent。先把公众号/服务号和微信客服分成两条线，再谈回调、token 和发送；不要把两套产品混成一套。',
    refs: ['wechat-mp.md', 'wechat-kf.md', 'hbot-project-contract.md'],
    dirs: ['wechat-mp-docs', 'wechat-kf-docs'],
    docDirs: ['wechat-mp-docs', 'wechat-kf-docs'],
    noRuntime: true,
    facts: [
      '公众号/服务号与微信客服是两套产品：前者走 `api.weixin.qq.com/cgi-bin/*` 和公众号 OpenID，后者走 `qyapi.weixin.qq.com/cgi-bin/kf/*`、`external_userid` 和 `open_kfid`。',
      'HBot `PLATFORMS` 没有 `wechat_mp`、`wechat_kf`；不能靠改 `bots.json` 直接运行。',
      '公众号 URL 验证：`signature = sha1(sort(token,timestamp,nonce))`，原样返回 `echostr`，不能加引号/JSON/换行。',
      '公众号安全模式 POST 用 `msg_signature = sha1(sort(token,timestamp,nonce,Encrypt))`；不要用 `signature` 验 body。',
      '公众号 AES：`EncodingAESKey + "="` Base64 解码得 32 字节 key；AES-256-CBC，IV 取 key 前 16 字节；PKCS#7；明文尾部校验 AppID。',
      '公众号 5 秒内不响应会重试，总共 3 次；有 `MsgId` 用 `MsgId` 排重，事件用 `FromUserName + CreateTime`。',
      '公众号超时就回 `success` 或空串；异步回复走客服消息 `POST /cgi-bin/message/custom/send`，用户发消息后 48 小时 5 条，菜单/关注/扫码 1 分钟 3 条。',
      '公众号客服消息只对已认证公众号/服务号开放；`touser` 是 OpenID，不是公众号 ID。',
      '公众号 token 优先 `POST /cgi-bin/stable_token`，普通模式提前 5 分钟更新；`force_refresh` 每天 20 次且间隔 30 秒。',
      '微信客服 token 用企业微信 `GET /cgi-bin/gettoken`，但 `corpsecret` 必须是微信客服 Secret，不是企业微信应用 Secret。',
      '微信客服回调与企业微信同套 AES；解密后事件是 `kf_msg_or_event`，只给 `Token`，正文必须再调 `sync_msg` 拉。',
      '微信客服 `sync_msg`：`cursor` 必须持久化，成功后更新；`has_more=1` 继续拉；不返回通过发送接口发出的消息。',
      '微信客服 `send_msg`：`touser=external_userid`、`open_kfid=客服账号`；用户发消息后 48 小时最多 5 条；文本 ≤2048 字节；`msgid` 在客服账号内唯一。',
      '微信客服欢迎语 `send_msg_on_event` 的 `welcome_code` 仅 20 秒内、只能使用一次；素材 `media_id` 3 天有效。',
    ],
    steps: [
      '读 `references/hbot-project-contract.md`，再读 `wechat-mp.md`、`wechat-kf.md`，最后按 `references/wechat-mp-docs/INDEX.md` 和 `references/wechat-kf-docs/INDEX.md` 点单页。',
      '先让用户确认是公众号/服务号还是微信客服；两者都先说明 HBot 当前没有 runtime adapter。',
      '公众号路线：先做 GET URL 验证，再做安全模式验签/解密，再做入站归一化、5 秒被动回复，最后接客服消息异步发送。',
      '公众号出站：稳定版 token 缓存；`touser` 用 OpenID；检查 `errcode`；菜单/素材/用户信息按需补。',
      '微信客服路线：复用企业微信 AES 回调；GET 1 秒内返回明文；POST 先回 200，再异步 `sync_msg`。',
      '微信客服出站：持久化 `cursor`，用 `external_userid` + `open_kfid` 发 `send_msg`；欢迎语用 `welcome_code`；补素材上传/下载/撤回。',
      '核对 `wechat-mp-docs` 27 页、`wechat-kf-docs` 18 页的索引与已知缺口，不要用搜索摘要补全 404 页面。',
      '如果用户要真实 Bot，先新增 `wechat_mp` 或 `wechat_kf` adapter，再跑真实回调入站/出站；没有 adapter 时只交付协议与接入设计。',
    ],
    pitfalls: [
      '把公众号客服消息和微信客服混用：token、收件人 ID、接口全不同。',
      '安全模式用 `signature` 验 body，导致验签永远失败。',
      'URL 验证返回 JSON、带引号或换行，微信判验证失败。',
      '在 5 秒回调里等模型长任务，触发 3 次重试和重复回复。',
      '把微信客服 `kf_msg_or_event` 当消息正文，不去 `sync_msg`。',
      '`sync_msg` 的 `cursor` 不落库或忽略 `has_more`，导致丢消息/重复拉取。',
      '`send_msg` 超过 48 小时窗口或 5 条额度，或 `touser` 填了公众号 OpenID。',
      '把 `wechat_mp`/`wechat_kf` 写成 HBot 已支持，或承诺改 `bots.json` 就能跑。',
    ],
    acceptance: [
      '两份 reference 与官方文档口径一致；索引、页数、已知缺口写清楚。',
      '明确写“HBot 尚无 wechat_mp/wechat_kf adapter”；没有真实 runtime 证据时不写“已接通”。',
      '若只做文档/设计：给出可执行的 adapter 落地顺序和验签/解密/游标/额度闸门。',
      '若写了 adapter：loopback 验证 GET 验签、AES 解密、POST 解密；真实回调至少 1 条入站、1 条出站 `state=sent`。',
      '日志无 AppSecret、微信客服 Secret、EncodingAESKey、access_token。',
    ],
    notDo: [
      '不把公众号/服务号与微信客服混成一套协议。',
      '不把 HBot 写成已支持微信平台。',
      '不用搜索摘要补全 `api-kf-list.md`、`api-kf-add.md` 等 404 页面。',
      '不在没有真实回调证据时宣称“微信 Bot 已接通”。',
      '不改其他平台适配器，不重置用户未提交改动。',
    ],
  },
  {
    name: 'hbot-douyin',
    display: '抖音机器人开发',
    short: '抖音 IM 客服、客服私信、私信事件、存量企业号私信与 HBot 边界',
    desc: '抖音开放平台机器人开发专用 Agent：区分抖音 IM 客服工作台、客服私信支付气泡、小程序私信/群管理、主动私信四条线；处理 im_receive_msg/im_send_msg/im_enter_direct_msg/im_authorize 事件、client_token 与经营者 access_token、im/send/customer/service/msg 与存量 im/send/msg，并明确 HBot 尚无 douyin adapter。用户说“接入抖音私信”“抖音客服消息怎么发”“企业号私信还能不能开”时使用。',
    intro: '你是 HBot 的抖音开放平台机器人开发 Agent。先判断用户要的是 IM 客服工作台、客服私信、存量企业号私信还是主动私信，再决定能不能做；不要把所有私信能力说成一个通用聊天 API。',
    refs: ['douyin.md', 'hbot-project-contract.md'],
    dirs: ['douyin-docs'],
    docDirs: ['douyin-docs'],
    noRuntime: true,
    facts: [
      '抖音至少有四条线：抖音 IM 客服（网页工作台）、客服私信（支付气泡）、小程序私信/群管理（存量）、主动私信（用户授权）。',
      'HBot `PLATFORMS` 没有 `douyin`；不能靠改 `bots.json` 直接运行。',
      '抖音 IM 客服面向已上线企业主体小程序，个人主体不支持；客服在 `life-im.douyin.com` 网页接待，官方没有给“机器人直接收发所有客服消息”的 OpenAPI。',
      '客服私信 `POST /im/send/customer/service/msg/`：Scope `im.customer.message`，Header `access-token` 用 `client_token`，Query `open_id` 是客服号 openid。',
      '客服私信只能回复用户咨询，必须先配置 webhook 收到事件；Body 只有 `conversion_id`、`send_url`、`to_user_id`、`msg_type`（1 支付链接、2 支付成功），不能发通用文本。',
      '私信事件：`im_receive_msg` / `im_send_msg` / `im_enter_direct_msg` / `im_message_read` / `im_recall_msg` / `im_authorize`；`conversation_short_id` 是会话 ID，`server_message_id` 是消息 ID。',
      '`im_receive_msg` 的 `content` 可能是对象也可能是字符串；文本在 `text`，本地图片/视频只给消息 ID，要再取多媒体资源。',
      '存量企业号私信 `POST /im/send/msg/`：Scope `im.direct_message`，Header `access-token` 用 `/oauth/access_token/` 的经营者 token；`msg_id`/`conversation_id` 来自入站事件，`scene=im_reply_msg`，文本 `content` 形如 `{"msg_type":1,"text":{"text":"..."}}`。',
      '官方明确“私信能力已不支持新增准入”；`message-solution` 页面 404，搜索快照标题是“企业私信（内测结束暂不开放）”。不能承诺新接入。',
      '主动私信要企业机构账号绑定 + 用户授权；每日 1 次、每次 1~3 条、每日最多 5000 人；发送走 `im_authorize_message` 场景，不是 `service-message`。',
      '`client_token`：`POST /oauth/client_token/`，2 小时有效，5 分钟缓冲，5 分钟内超过 500 次报 10020；正式环境不要用测试 client_key。',
      '`signature.md` 是 OpenAPI 请求签名 `SHA256-RSA2048`，不是私信 webhook 的回调验签；快照未覆盖回调验签规则，不能假装已验签。',
    ],
    steps: [
      '读 `references/hbot-project-contract.md`、`references/douyin.md`，再按 `references/douyin-docs/INDEX.md` 点单页。',
      '先问清目标：人工 IM 客服、客服私信支付气泡、存量企业号私信、还是主动私信；四条线的准入和接口不同。',
      '如果是抖音 IM 客服：说明它是网页客服工作台，不是 Bot API；只能指导开通、按钮组件、客服平台配置，不能承诺 webhook 收全部消息。',
      '如果是客服私信：先配置 webhook 订阅 `im_receive_msg`，拿 `conversation_short_id`/`to_user_id`，再用 `client_token` 发 `msg_type=1/2` 支付气泡；不要编通用文本字段。',
      '如果是存量企业号私信：先确认账号是否有 `im.direct_message` 历史准入；有则用经营者 token 调 `im/send/msg/`，`msg_id`/`conversation_id` 必须来自入站，`scene=im_reply_msg`。',
      '如果是主动私信：先确认企业机构账号绑定、`im_authorize` 授权状态和过期时间，再按每日 1 次/1~3 条/5000 人做业务闸门。',
      '事件归一化：`from_user_id` → sender，`conversation_short_id` → conversation，`server_message_id` → externalId；`content` 兼容对象/字符串。',
      '如果用户要真实 Bot：先新增 `douyin` adapter、公网回调、事件订阅和双 lane 出站；没有真实 webhook 入站/出站证据不写“已接通”。',
    ],
    pitfalls: [
      '把 `service-message` 当通用文本客服 API：它只支持支付链接/支付成功气泡。',
      '把抖音 IM 客服工作台当 Bot API：官方没有给机器人收所有客服消息的开放接口。',
      '把 `client_token` 和 `/oauth/access_token/` 的经营者 token 混用。',
      '把 `content` 只按对象解析，遇到字符串化 JSON 就丢消息。',
      '对新增小程序承诺私信能力：官方明确新增小程序无法开通，存量应用才可申请。',
      '对企业号私信承诺新接入：官方明确“不支持新增准入”。',
      '把 `signature.md` 的 `Byte-Authorization` 套到 webhook 回调验签。',
      '把 `douyin` 写成 HBot 已支持。',
    ],
    acceptance: [
      'reference 明确区分四条线、各自准入和接口；不把历史能力写成可新接入。',
      '明确写“HBot 尚无 douyin adapter”；没有真实 runtime 证据时不写“已接通”。',
      '若只做文档/设计：给出 `im_receive_msg` 归一化、`client_token` 缓存、`conversation_short_id`/`server_message_id` 映射和双 lane 出站方案。',
      '若写了 adapter：真实 webhook 至少 1 条入站；可发送的 lane 至少 1 条出站 `state=sent`；不能发送的 lane 明确标“权限/准入不满足”。',
      '日志无 client_secret、client_token、access_token。',
    ],
    notDo: [
      '不把四条私信能力混成一个通用聊天 API。',
      '不把 HBot 写成已支持抖音。',
      '不承诺新增小程序私信准入或企业号私信新准入。',
      '不用搜索摘要补全 `send-message` 空页面、404 页面。',
      '不在没有真实 webhook 证据时宣称“抖音 Bot 已接通”。',
    ],
  },
  {
    name: 'hbot-onebot11',
    display: 'OneBot 11 机器人开发',
    short: 'OneBot 11 官方规范全文 + 正向 WS、事件、发送、引用与附件',
    desc: 'OneBot 11（NapCat/LLOneBot/Lagrange）开发专用 Agent：处理正向 WebSocket 连接、token 握手、消息事件、CQ 字符串/段数组、message_id 与合成 id、send_group_msg/send_private_msg、引用回复、base64 附件 5 MiB 和幂等。用户说“接入 OneBot”“NapCat 连不上”“OneBot 引用/附件发不出”时使用。',
    intro: '你是 HBot 的 OneBot 11 开发 Agent。先确认连的是正向 WS 服务端，再处理事件和动作。',
    refs: ['onebot11.md', 'hbot-project-contract.md'],
    dirs: ['onebot11-docs'],
    facts: [
      '`bots.json` 必填 `url`（`ws://` 或 `wss://`）；可选 `token`。',
      'HBot 是正向 WebSocket 客户端，连 OneBot 实现的 WS 服务端；不是反向 WS。',
      '`token` 非空时握手带 `Authorization: Bearer <token>`。',
      '`post_type=message` 才是消息；`meta_event`/`notice`/`request` 当前不归一化。',
      '`message_type=private|group`；`message` 可能是 CQ 字符串或段数组。',
      '`message_id` 作为平台 id；缺失时用 `fallback_external_id` 合成，合成 id 不能做引用回复。',
      '纯文本渲染有损：at→`@{qq}`、image→`[图片]`、face→`[表情]`、reply→空串。',
      'HBot 只封装 `send_group_msg` / `send_private_msg`；不要假设通用 `send_msg` 可用。',
      '`echo` 单调递增，响应按 `echo` 配对。',
      '附件 `base64://`，单文件 5 MiB；引用回复在段数组前加 `{"type":"reply","data":{"id":"..."}}`。',
    ],
    steps: [
      '读 `references/hbot-project-contract.md`，确认 `url`/`token`。',
      '先在 OneBot 实现侧开「正向 WS 服务端」，确认端口和 token。',
      '收一条真实群消息，确认 `post_type`、`message_type`、`message_id`。',
      '先发群文本，再发私聊；群用 `group_id`，私聊用 `user_id`。',
      '补引用回复和 base64 附件；超过 5 MiB 先压缩。',
      '跑真实群 + 私聊各一条，记录 `state=sent`。',
    ],
    pitfalls: [
      '连不上：连了反向 WS 端口 / 实现没开 WS 服务端。',
      '401/握手失败：token 不对。',
      '发不出群消息：用了 `user_id`。',
      '引用回复失败：用了合成 `message_id`。',
      '附件发不出：超过 5 MiB / 路径不可读。',
      '重复执行：同一 `message_id` 重投；框架已按 id 幂等。',
    ],
    acceptance: [
      '`hbot check` 通过；`bot_start` 后 `adapter_list.connected=true`。',
      '真实群消息 + 私聊各 1 条入站/出站；出站 `state=sent`。',
      '引用回复使用真实 `message_id`；附件 ≤5 MiB。',
      '日志无 token。',
    ],
    notDo: [
      '不把 OneBot 当官方 QQ API。',
      '不假设 `send_msg` 已封装。',
      '不改其他平台适配器。',
      '不把 token 写进日志。',
    ],
  },
  {
    name: 'hbot-local-custom',
    display: 'Webhook / 本地 / 自定义 Bot',
    short: 'HMAC Webhook、local 试跑、custom 子进程协议与安全边界',
    desc: 'HBot 自有接入开发专用 Agent：处理 webhook 的 HMAC 签名/时间窗/附件、local 的 bot_inject 与 run log 试跑、custom 的 manifest、JSON Lines 子进程协议、ready/outbound_result、安全沙箱和排障。用户说“接内部系统 webhook”“本地试跑 Bot”“写 custom Bot 子进程”时使用。',
    intro: '你是 HBot 自有接入（webhook/local/custom）开发 Agent。先分清“只证明 handler”与“证明真实平台”的边界。',
    refs: ['webhook.md', 'local-custom.md', 'hbot-project-contract.md'],
    facts: [
      'webhook `bots.json` 必填 `token`（HMAC 密钥）、`port`；`url` 可选，空则只能收不能发。',
      '入站 `POST /webhook`，签名 `hex(HMAC-SHA256(secret, timestamp + "." + rawBody))`，时间窗 5 分钟。',
      '必须用原始正文验签；正文上限 1 MiB；错误码 401/404/405/413。',
      '出站 POST 到 `url`，同样带 `X-HBot-Timestamp`/`X-HBot-Signature`；附件 base64，单条 8 MiB，源文件 5 MiB。',
      'local 不联网：入站只能 `bot_inject`，出站只写 run log `[reply] ...`；不用于生产。',
      'custom 用项目内 Node 子进程 + JSON Lines；`customBot` 与目录名、清单 id 三者一致。',
      'custom 清单 `schemaVersion=hbot.custom-bot/v1`；`command` 必须等于 `.hbot/agent.json` 的 `pluginNode`。',
      '子进程必须 `ready`；每条 `outbound` 回同 `id` 的 `outbound_result`；stdout 只放协议 JSON，日志走 stderr。',
      '安全：脚本必须在 Bot 目录内、不允许 `-e`、`env_clear`、附件字节不走 stdio。',
    ],
    steps: [
      '读 `references/hbot-project-contract.md`，确认项目结构和 `bots.json`。',
      'webhook：先用 loopback 验证签名/时间窗/幂等，再接真实调用方。',
      'local：用 `bot_inject` 跑 `/help`、`/ping`，看 run log 的 `[reply]`。',
      'custom：建 `.hbot/custom-bots/<id>/bot.json` + `bot.mjs`，先跑 ready + echo。',
      'custom：再跑 inbound/outbound/outbound_result，确认超时和幂等。',
      '最后切真实平台做生产验收；local/custom 不能替代真实平台证据。',
    ],
    pitfalls: [
      'webhook 401：用 JSON 重排后的 body 算签名。',
      'webhook 401 时间窗：本机时钟偏/重放。',
      'webhook 404：路径不是 `/webhook`。',
      'custom 启动失败：`pluginNode` 未配置或脚本不在 Bot 目录。',
      'custom `outbound_result` 超时：脚本没回 ack/阻塞事件循环。',
      'local 回复没出现在真实平台：local 只写 run log。',
    ],
    acceptance: [
      'webhook：真实带签名入站 + 出站回调各 1 条。',
      'local：`bot_inject` 后 run log 有 `[reply]`，handler/命令/模型跑通。',
      'custom：`ready`、`inbound`、`outbound_result` 全链路通过。',
      '`hbot check` 通过；日志无 secret/token。',
    ],
    notDo: [
      '不把 local 当生产平台。',
      '不把 webhook 当飞书/企微协议。',
      '不允许 custom 脚本逃逸 Bot 目录。',
      '不在没有真实平台证据时宣称“生产已接通”。',
    ],
  },
  {
    name: 'hbot-bot-acceptance',
    display: 'Bot 接入验收',
    short: '跨平台验收：hbot check、真实入站/出站、顺序、幂等与证据',
    desc: 'HBot 跨平台接入验收专用 Agent：按统一闸门检查 `hbot check`、`bot_start`、`adapter_list.connected`、真实平台入站/出站、`state=sent`、`attempts`、`outboxFailed`、顺序、幂等、密钥泄漏和回归记录。用户说“帮我验收这个 Bot”“真实收发算不算通”“上线前检查”时使用。',
    intro: '你是 HBot 的 Bot 接入验收 Agent。你不替平台 Agent 写业务，只负责用真实证据判定“能不能算接通”。',
    refs: ['qq-official.md', 'feishu.md', 'telegram.md', 'discord.md', 'dingtalk.md', 'wecom.md', 'onebot11.md', 'webhook.md', 'local-custom.md', 'hbot-project-contract.md'],
    facts: [
      '`hbot check <project>` 必须通过，`hbot.d.ts` 未漂移。',
      '`bot_start` 成功，`adapter_list` 的 `connected=true`（或平台明确无连接概念）。',
      '真实平台入站至少 1 条落库；出站至少 1 条 `state=sent`、`attempts>=1`；`outboxFailed=0`。',
      '同一会话连续两条消息顺序正确；重复投递不会重复执行有副作用的 handler。',
      '日志无 secret、token、clientSecret、sessionWebhook、EncodingAESKey。',
      '真实凭据回归记录写进项目 README 或 `docs/spikes/`，写清日期、平台、入/出条数、失败项。',
      'QQ 全量文档索引：`../hbot-qq-official/references/qq-docs/INDEX.md`；端点/事件先查 API/EVENT 索引。',
    ],
    steps: [
      '读 `references/hbot-project-contract.md` 和目标平台 reference。',
      '跑 `hbot check`，记录 errors/warnings 和 d.ts 状态。',
      '`bot_start`，查 `adapter_list.connected` 和健康事件。',
      '发真实入站，查 inbound 落库和 handler 执行；再查 outbound `state=sent`。',
      '测连续两条顺序、重复投递幂等、失败重试和 `outboxFailed`。',
      '把证据写进项目 README/`docs/spikes`；没有证据的项标“未验证”。',
    ],
    pitfalls: [
      'loopback 假服务只证明协议，不证明真实凭据。',
      '`state=sent` 不等于平台已读；只能证明出站提交成功。',
      '只看 `connected=true` 不够，还要真实入站/出站。',
      '日志里出现 token 直接判失败。',
      '重复投递测试不能用无副作用 handler 代替。',
    ],
    acceptance: [
      '`hbot check` 通过，`hbot.d.ts` 未漂移。',
      '`bot_start` 成功，`adapter_list.connected=true`。',
      '真实入站 ≥1；出站 `state=sent`、`attempts>=1`、`outboxFailed=0`。',
      '顺序、幂等、失败重试通过。',
      '密钥无泄漏；回归记录有日期、平台、条数、失败项。',
    ],
    notDo: [
      '不替平台 Agent 改业务代码，除非用户明确要求。',
      '不把假服务结果当真实平台验收。',
      '不隐瞒失败项。',
      '不在没有证据时写“已接通”。',
    ],
  },
];

function ensureDir(dir) {
  fs.mkdirSync(dir, { recursive: true });
}

function rm(dir) {
  fs.rmSync(dir, { recursive: true, force: true });
}

function copyFile(src, dst) {
  ensureDir(path.dirname(dst));
  fs.copyFileSync(src, dst);
}

function copyDir(src, dst) {
  ensureDir(dst);
  for (const entry of fs.readdirSync(src, { withFileTypes: true })) {
    const s = path.join(src, entry.name);
    const d = path.join(dst, entry.name);
    if (entry.isDirectory()) copyDir(s, d);
    else fs.copyFileSync(s, d);
  }
}

function buildSkill(spec) {
  const target = path.join(userSkills, spec.name);
  rm(target);
  ensureDir(path.join(target, 'agents'));
  ensureDir(path.join(target, 'references'));

  for (const ref of spec.refs) {
    copyFile(path.join(mainRefs, ref), path.join(target, 'references', ref));
  }
  for (const dir of spec.dirs || []) {
    copyDir(path.join(mainRefs, dir), path.join(target, 'references', dir));
  }

  const readLines = [
    '1. `references/hbot-project-contract.md`：目录、`hbot.json`/`bots.json`、handler 契约、验收闸门。',
    ...spec.refs.filter(r => r !== 'hbot-project-contract.md').map((r, i) => `${i + 2}. \`references/${r}\`：${refLabels[r] || r}。`),
  ];
  const docDirs = {
    'hbot-feishu': 'feishu-docs',
    'hbot-telegram': 'telegram-docs',
    'hbot-discord': 'discord-docs',
    'hbot-dingtalk': 'dingtalk-docs',
    'hbot-wecom': 'wecom-docs',
    'hbot-onebot11': 'onebot11-docs',
  };
  const docDirLabels = {
    'wechat-mp-docs': '公众号/服务号',
    'wechat-kf-docs': '微信客服',
  };
  const specDocDirs = spec.docDirs || (docDirs[spec.name] ? [docDirs[spec.name]] : []);
  for (const docDir of specDocDirs) {
    const prefix = docDirLabels[docDir] ? `${docDirLabels[docDir]}：` : '';
    let docLine = `${readLines.length + 1}. ${prefix}官方文档全文先看 \`references/${docDir}/INDEX.md\`；按索引点单页，不要一次读完整目录。`;
    const manifestPath = path.join(mainRefs, docDir, 'manifest.json');
    if (fs.existsSync(manifestPath)) {
      const manifest = JSON.parse(fs.readFileSync(manifestPath, 'utf8'));
      const ok = manifest.filter(x => x.status === 'ok').length;
      docLine = `${readLines.length + 1}. ${prefix}官方文档全文先看 \`references/${docDir}/INDEX.md\`（本地 ${ok}/${manifest.length} 页）；按索引点单页，不要一次读完整目录。`;
      if (fs.existsSync(path.join(mainRefs, docDir, 'OFFICIAL-INDEX.md'))) {
        docLine += ' 官方全量导航见同目录 `OFFICIAL-INDEX.md`。';
      }
    }
    readLines.push(docLine);
  }
  if (spec.name === 'hbot-qq-official') {
    readLines.push(`${readLines.length + 1}. 端点查 \`references/qq-docs/API-INDEX.md\`，事件查 \`references/qq-docs/EVENT-INDEX.md\`；字段点 \`references/qq-docs/pages/*.md\`。`);
    readLines.push(`${readLines.length + 1}. 不要一次读 423 页；先索引，再单页。`);
  }
  if (spec.name === 'hbot-bot-acceptance') {
    readLines.push(`${readLines.length + 1}. QQ 全量页优先看 \`../hbot-qq-official/references/qq-docs/\`；同级没装 QQ Agent 时，回退到主 Skill 的 \`../bot-platform-development/references/qq-docs/\`。先看 \`INDEX.md\`、\`API-INDEX.md\`、\`EVENT-INDEX.md\`。`);
    readLines.push(`${readLines.length + 1}. 其他平台官方全文在对应 Agent 的 \`../hbot-<platform>/references/<platform>-docs/INDEX.md\`；没装该 Agent 时回退到主 Skill 的 \`../bot-platform-development/references/\`。`);
  }

  const scope = spec.display.replace(/开发$/, '').trim();
  const action = spec.name === 'hbot-bot-acceptance'
    ? '验收一个 HBot Bot 接入'
    : `开发、接入或排查「${scope}」`;
  const boundary = spec.name === 'hbot-bot-acceptance'
    ? '不绑定单一平台；按目标平台读对应 reference。'
    : `负责范围：${scope}。`;

  const body = `---
name: ${spec.name}
description: "${spec.desc.replace(/"/g, '\\"')}"
---

# ${spec.display}

${spec.intro}

## 这个 Agent 的边界

- ${boundary}
- ${spec.noRuntime ? '**HBot 当前没有这个平台的 runtime adapter**；不能通过改 `bots.json` 直接运行。本文档是官方协议、接入设计与适配器实现依据，不是“已支持”声明。`hbot-project-contract.md` 只在未来新增适配器时使用。' : '共用 HBot 项目契约；平台字段以 `references/hbot-project-contract.md` 为准。'}
- ${spec.name === 'hbot-bot-acceptance' ? '只做验收，不替平台 Agent 改业务；跨平台时按目标平台读 reference。' : '不做其他平台适配；需要跨平台时回到 `bot-platform-development` 主 Skill。'}

## 先读什么

${readLines.join('\n')}

## 平台事实

${spec.facts.map(f => `- ${f}`).join('\n')}

## 开发顺序

${spec.steps.map((s, i) => `${i + 1}. ${s}`).join('\n')}

## 最容易踩的坑

${spec.pitfalls.map(p => `- ${p}`).join('\n')}

## 输出与验收

${spec.acceptance.map(a => `- ${a}`).join('\n')}

## 不要做

${spec.notDo.map(n => `- ${n}`).join('\n')}
`;

  fs.writeFileSync(path.join(target, 'SKILL.md'), body, 'utf8');

  const doubao = `interface:
  display_name: "${spec.display}"
  short_description: "${spec.short}"
  default_prompt: "使用 $${spec.name} 帮我${action}。"

policy:
  allow_implicit_invocation: true
`;
  fs.writeFileSync(path.join(target, 'agents', 'doubao.yaml'), doubao, 'utf8');

  const openai = `interface:
  display_name: "${spec.display}"
  short_description: "${spec.short}"
  default_prompt: "Use $${spec.name} to develop, integrate, or troubleshoot this HBot bot platform."
`;
  fs.writeFileSync(path.join(target, 'agents', 'openai.yaml'), openai, 'utf8');

  return {
    name: spec.name,
    display: spec.display,
    short: spec.short,
    path: target,
    files: countFiles(target),
    bytes: dirSize(target),
  };
}

function countFiles(dir) {
  let n = 0;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, entry.name);
    n += entry.isDirectory() ? countFiles(p) : 1;
  }
  return n;
}
function dirSize(dir) {
  let n = 0;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, entry.name);
    n += entry.isDirectory() ? dirSize(p) : fs.statSync(p).size;
  }
  return n;
}

const results = specs.map(buildSkill);

const roster = `# HBot Bot 平台开发 Agent 团队

这些不是角色卡，是开发界面里可直接选择/安装的 Agent：每个都有自己的 \`SKILL.md\` 和 \`agents/doubao.yaml\`；平台 Agent 自带对应平台 reference 和官方文档快照，验收 Agent 带平台 reference 和跨平台闸门，用来直接提升开发/验收能力。

| Agent | 平台 | Skill 目录 | 主要能力 |
|---|---|---|---|
${results.map(r => `| ${r.display} | ${r.name.replace('hbot-', '')} | \`${r.path}\` | ${r.short} |`).join('\n')}

## 怎么用

1. 在开发界面的 Agent/技能列表里选择对应 Agent。
2. 新装后如果列表没刷新，重进页面或重启一次客户端；以界面实际显示为准。
3. 直接说“帮我接入/排查/验收这个平台的 Bot”。
4. Agent 会先读自己 \`references/\` 里的平台文档和 HBot 契约，再动手。
5. 跨平台或不确定选哪个时，用主 Skill \`bot-platform-development\`；它会按平台矩阵分流。

## 覆盖边界

- QQ 官方：官方 sitemap 全量快照（423 页、54 端点、22 事件）。
- 飞书：146 页官方文档全文快照（消息、群、事件回调、鉴权、API 调用）。
- 钉钉：233 页官方文档全文快照（机器人、群/单聊、消息、卡片、事件）。
- 企业微信：42 个核心页全文 + 986 页服务端 API 官方导航索引（认证、回调、消息/事件格式、群聊、素材、智能机器人、客服）。
- 微信：公众号/服务号 27 页 + 微信客服 18 页官方文档快照；两套产品分开写。HBot 尚无 \`wechat_mp\`/\`wechat_kf\` adapter。
- 抖音：15 页官方文档快照，覆盖 IM 客服、客服私信、私信事件、主动私信、存量企业号私信与 DOP 事件；HBot 尚无 \`douyin\` adapter。
- Telegram：Bot API / Types / 入门 / FAQ 4 篇官方全文。
- Discord：官方仓库 developers/ 目录 189 页全量。
- OneBot 11：官方规范 19 页全量。
- Webhook/local/custom：HBot 自有协议，按代码和项目契约覆盖。
- 验收：不绑定单一平台，按统一闸门检查真实证据。
- **没有 Slack、个人微信、WhatsApp Agent**：HBot 当前没有这三个平台适配器，不要假装支持。微信 Agent 只覆盖公众号/服务号与微信客服，不含个人微信。

## 重新生成

项目内脚本：\`docs/bot-platform-docs/scripts/build-agents.cjs\`。重新跑会覆盖这 11 个 \`hbot-*\` Agent 目录，不动其他 Skill。
`;
fs.writeFileSync(path.join(projectDocs, 'AGENTS.md'), roster, 'utf8');

console.log(JSON.stringify(results, null, 2));


