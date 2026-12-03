# 微信客服

来源：企业微信开发者中心「微信客服」官方文档（`https://developer.work.weixin.qq.com/document/path/<page_id>`）、`references/wechat-kf-docs/`。日期：2026-12-01。

## 1. 产品定位与 HBot 边界

微信客服是独立的「微信客服」产品，入口在视频号、微信内网页、公众号、小程序、搜一搜品牌官方区、微信支付凭证、App 和微信外网页。它**不是公众号客服消息**：

- 公众号客服消息：`api.weixin.qq.com/cgi-bin/message/custom/send`，收件人是公众号 OpenID；
- 微信客服：`qyapi.weixin.qq.com/cgi-bin/kf/*`，收件人是微信客服 `external_userid`，发送账号是 `open_kfid`；
- 两者 access_token 来源、回调协议、消息 ID 都不同，不能混用。

**HBot 当前没有 `wechat_kf` 适配器。** `PLATFORMS` 只有 `qq_official`、`feishu`、`telegram`、`discord`、`dingtalk`、`wecom`、`onebot11`、`webhook`、`local`、`custom`。本文是官方协议和接入设计，不是“HBot 已支持”的声明。

微信客服与企业微信共用 `access_token` 获取接口和回调配置协议；但业务接口只接受**微信客服 Secret** 换来的 token，不能用企业微信应用 Secret 代替。

## 2. 前置配置

1. 企业微信管理后台开通微信客服，创建客服账号，拿到 `open_kfid`；
2. 在「微信客服 - 开发配置」拿到微信客服 Secret（不是企业微信应用 Secret）；
3. 配置回调 URL、Token、EncodingAESKey；
4. 回调服务必须同时支持 GET 和 POST；
5. 用 `gettoken` 取 token，缓存到过期前。

若新增 HBot 适配器，建议连接字段：

```json
{
  "platform": "wechat_kf",
  "appId": "企业 CorpID",
  "clientSecret": "微信客服 Secret",
  "token": "回调 Token",
  "encryptKey": "43 位 EncodingAESKey",
  "port": 8084,
  "path": "/wechat/kf/events"
}
```

`appId` 在企业微信体系里是 CorpID；`clientSecret` 必须是微信客服的 Secret，不能填应用 Secret。

## 3. 获取 access_token

```http
GET https://qyapi.weixin.qq.com/cgi-bin/gettoken?corpid=ID&corpsecret=SECRET
```

返回：

```json
{
  "errcode": 0,
  "errmsg": "ok",
  "access_token": "accesstoken000001",
  "expires_in": 7200
}
```

要点：

- 每个应用/产品的 Secret 独立，token 也独立；微信客服接口只认微信客服 Secret 的 token；
- 有效期 7200 秒，有效期内重复获取返回相同结果；
- 必须缓存，不能频繁调用，否则会被频率拦截；
- 企业微信可能提前使 token 失效，要能在 `42001` 等错误时重新获取；
- token 至少预留 512 字节存储，不返回前端、不落日志。

## 4. 回调：URL 验证与解密

回调配置与企业微信一致，参考 `pages/callback-config.md`。

### 4.1 GET 验证

```http
GET /wechat/kf/events?msg_signature=...&timestamp=...&nonce=...&echostr=...
```

步骤：

1. 参数做 URL decode；
2. `msg_signature = sha1(sort(token, timestamp, nonce, echostr))`；
3. 校验通过后，AES 解密 `echostr`；
4. 取解密后的 `msg` 字段；
5. **1 秒内返回明文**，不能加引号、BOM、换行。

### 4.2 POST 业务回调

请求体是加密信封：

```xml
<xml>
  <ToUserName><![CDATA[ww12345678910]]></ToUserName>
  <Encrypt><![CDATA[base64...]]></Encrypt>
</xml>
```

`msg_signature = sha1(sort(token, timestamp, nonce, Encrypt))`。

解密规则同企业微信：

- `EncodingAESKey` 43 字符，Base64 解码时补 `=`，得到 32 字节 key；
- AES-256-CBC，IV = key 前 16 字节；
- PKCS#7 填充，块大小 32 字节；
- 明文结构：`random(16B) + msg_len(4B 大端) + msg + receiveid`；
- 校验尾部 `receiveid`（企业 CorpID）。

企业微信服务器 5 秒内收不到响应会重试，总共 3 次；HTTP 200 才算接收成功，其他状态码会被当失败重试。

### 4.3 解密后的业务事件

```xml
<xml>
  <ToUserName><![CDATA[ww12345678910]]></ToUserName>
  <CreateTime>1348831860</CreateTime>
  <MsgType><![CDATA[event]]></MsgType>
  <Event><![CDATA[kf_msg_or_event]]></Event>
  <Token><![CDATA[ENCApHxnGDNAVNY4AaSJKj4Tb5mwsEMzxhFmHVGcra996NR]]></Token>
</xml>
```

- `Event` 固定 `kf_msg_or_event`；
- `Token` 是调用 `sync_msg` 的拉取凭证，10 分钟内有效；
- 回调本身**不携带消息正文**，必须再调 `sync_msg` 主动拉取。

## 5. 拉取消息：sync_msg

```http
POST https://qyapi.weixin.qq.com/cgi-bin/kf/sync_msg?access_token=ACCESS_TOKEN
Content-Type: application/json
```

请求：

```json
{
  "cursor": "4gw7MepFLfgF2VC5npN",
  "token": "ENCApHxnGDNAVNY4AaSJKj4Tb5mwsEMzxhFmHVGcra996NR",
  "limit": 1000,
  "voice_format": 0
}
```

参数：

| 字段 | 必填 | 说明 |
|---|---|---|
| `cursor` | 否 | 上次返回的 `next_cursor`；首次不填 |
| `token` | 否 | 回调事件里的 `token`，10 分钟内有效；不填会受严格频率限制 |
| `limit` | 否 | 默认/最大 1000；可能少于 limit，要结合 `has_more` |
| `voice_format` | 否 | 0-AMR，1-Silk，默认 0 |

返回：

```json
{
  "errcode": 0,
  "errmsg": "ok",
  "next_cursor": "4gw7MepFLfgF2VC5npN",
  "has_more": 1,
  "msg_list": [
    {
      "msgid": "from_msgid_4622416642169452483",
      "open_kfid": "wkAJ2GCAAASSm4_FhToWMFea0xAFfd3Q",
      "external_userid": "wmAJ2GCAAAme1XQRC-NI-q0_ZM9ukoAw",
      "send_time": 1615478585,
      "origin": 3,
      "msgtype": "text",
      "text": { "content": "hello world", "menu_id": "MENU_ID" }
    }
  ]
}
```

关键语义：

- `origin=3` 客户回复，`origin=4` 系统推送；
- **不返回通过发送接口发出的消息**，所以不能靠 `sync_msg` 做完整双向聊天记录；
- 必须持久化 `next_cursor`，每次请求带上，成功后更新；丢失会导致从头拉取或消息延迟；
- 不能因为 `msg_list` 为空就停止，`has_more=1` 时继续拉；
- 消息类型：`text`、`image`、`voice`、`video`、`file`、`location`、`event`；
- 图片/语音/视频/文件只给 `media_id`，要再调素材下载接口取字节。

`msgtype=event` 的常见事件：

- `enter_session`：用户进入会话，带 `open_kfid`、`external_userid`、`scene`、`scene_param`、`welcome_code`；
- `msg_send_fail`：发送失败，`fail_msgid`、`fail_type`（0 未知、10 用户拒收）；
- `location_switch_change`：地理位置授权开关变化；
- `location_report`：地理位置上报。

`welcome_code` 只在“过去 48 小时未收过欢迎语且未向客服发过消息”时返回，且**20 秒内、只能使用一次**。

## 6. 发送消息：send_msg

```http
POST https://qyapi.weixin.qq.com/cgi-bin/kf/send_msg?access_token=ACCESS_TOKEN
Content-Type: application/json
```

请求：

```json
{
  "touser": "EXTERNAL_USERID",
  "open_kfid": "OPEN_KFID",
  "msgid": "MSGID",
  "msgtype": "text",
  "text": { "content": "你好" }
}
```

规则：

- 用户在 48 小时内主动发过消息，企业最多可发 **5 条**；用户再发消息后额度重置；
- `touser` 是客户 `external_userid`，`open_kfid` 是发送客服账号；
- `msgid` 可省略；指定时必须在客服账号内唯一，≤32 字节，正则 `[0-9a-zA-Z_-]*`；
- 文本 `content` ≤2048 字节；
- 返回 `{"errcode":0,"errmsg":"ok","msgid":"..."}`；
- 支持文本、图片、语音、视频、文件、图文链接、小程序、菜单、地理位置、名片；
- 名片消息限制更严：成员要有客户联系权限，48 小时内客户主动发过消息，且 48 小时只能发一条。

媒体消息先走素材上传：

```http
POST https://qyapi.weixin.qq.com/cgi-bin/media/upload?access_token=...&type=image|voice|video|file
Content-Type: multipart/form-data
```

字段名 `media`，返回 `media_id`，**3 天有效**。限制：图片 2MB（JPG/PNG）、语音 2MB/60 秒/AMR、视频 10MB/MP4、文件 20MB。

菜单消息 `msgmenu` 支持 `click`、`view`、`miniprogram` 三种菜单项；用户点击 `click` 会自动回一条带菜单 ID 的文本消息。

## 7. 欢迎语：send_msg_on_event

```http
POST https://qyapi.weixin.qq.com/cgi-bin/kf/send_msg_on_event?access_token=ACCESS_TOKEN
Content-Type: application/json

{
  "code": "WELCOME_CODE",
  "msgid": "MSGID",
  "msgtype": "text",
  "text": { "content": "欢迎咨询" }
}
```

- `code` 来自 `enter_session` 事件的 `welcome_code`；
- 仅可使用一次，且必须在收到事件后 **20 秒内**调用；
- 只支持文本和菜单消息；
- 不要把它当普通主动推送；条件不满足时不会返回 `welcome_code`。

## 8. 客服账号管理

| 操作 | 方法与端点 |
|---|---|
| 获取客服账号列表 | `GET https://qyapi.weixin.qq.com/cgi-bin/kf/account/list?access_token=...` |
| 添加客服账号 | `POST https://qyapi.weixin.qq.com/cgi-bin/kf/account/add?access_token=...` |
| 删除客服账号 | `POST https://qyapi.weixin.qq.com/cgi-bin/kf/account/del?access_token=...` |
| 修改客服账号 | `POST https://qyapi.weixin.qq.com/cgi-bin/kf/account/update?access_token=...` |
| 获取客服账号链接 | `POST https://qyapi.weixin.qq.com/cgi-bin/kf/add_contact_way?access_token=...` |

账号列表返回 `open_kfid`、`name`、`avatar`。账号链接请求：

```json
{ "open_kfid": "OPEN_KFID", "scene": "12345" }
```

返回 `url`，可生成二维码。`scene` 非空时可在链接后拼 `scene_param=...`（URL encode，≤128 字节），进入会话事件会原样返回。链接参数不能修改或复制到其他链接，否则事件校验不通过。

## 9. 客户信息、撤回与素材

客户基础信息：

```http
POST https://qyapi.weixin.qq.com/cgi-bin/kf/customer/batchget?access_token=...
Content-Type: application/json

{
  "external_userid_list": ["wmxxx"],
  "need_enter_session_context": 1
}
```

返回昵称、头像、性别、`unionid`（需绑定微信开发者账号）、48 小时内最后一次进入会话上下文；无效 ID 在 `invalid_external_userid`。

撤回：

```http
POST https://qyapi.weixin.qq.com/cgi-bin/kf/recall_msg?access_token=...
{ "msgid": "MSGID", "open_kfid": "KFID" }
```

只能撤回 **2 分钟内**通过 `send_msg` 或 `send_msg_on_event` 发出的消息；如果发送时指定了 `msgid`，撤回要带 `open_kfid`。

企业状态：

```http
GET https://qyapi.weixin.qq.com/cgi-bin/kf/get_corp_qualification?access_token=...
```

返回视频号绑定状态。接待上限与企业主体验证、视频号绑定有关：未验证累计 100 位客户；已验证未绑定视频号每天 100 位；已验证且绑定视频号不限。该接口权限说明是“仅允许微信客服的第三方 Secret”，自建应用调用前要先核对权限。

素材下载：

```http
GET https://qyapi.weixin.qq.com/cgi-bin/media/get?access_token=...&media_id=...
```

## 10. 常见错误与排障

- `40001` / `42001`：token 无效或过期；确认用的是微信客服 Secret，不是企业微信应用 Secret；
- `40013`：CorpID 错；
- `40164`：IP 不在白名单；
- 回调 URL 验证失败：`echostr` 没解密、`msg_signature` 排序错、返回带了引号/换行；
- 回调重复：没在 5 秒内返回 200，或返回了非 200；
- `sync_msg` 拉不到：`token` 超过 10 分钟、`cursor` 丢失、没看 `has_more`；
- 发送失败 `95001` 等：先查 48 小时窗口和 5 条额度，再查 `open_kfid`/`external_userid` 是否匹配；
- 欢迎语失败：`welcome_code` 过期（20 秒）或已用过；
- 素材 400：类型/大小/格式不符，或 `media_id` 超过 3 天。

完整错误码见 `pages/error-codes.md`。

## 11. 新增 HBot 适配器的落地顺序

1. `PLATFORMS` 加 `wechat_kf`，补 `PlatformRouter`、`bots.json` 校验；
2. 复用企业微信的 AES 回调工具，但 token 用微信客服 Secret；
3. GET 验签解密并 1 秒内返回明文；POST 解密得到 `kf_msg_or_event`；
4. 收到事件后先回 200，再异步 `sync_msg`；持久化 `next_cursor`；
5. 归一化：`external_userid` → `senderId`，`open_kfid` → 机器人/客服账号，`msgid` → `externalId`，`msgtype` → 文本/媒体；
6. 出站 `send_msg`：`touser` 用 `external_userid`，`open_kfid` 用配置的客服账号，检查 `errcode`；
7. 补 `welcome_code` 欢迎语、素材上传/下载、撤回；
8. 真实微信客服会话至少 1 条入站 + 1 条出站，记录 `state=sent`；没有真实回调证据不算接通。

## 12. 官方文档地图

- 总索引：`references/wechat-kf-docs/INDEX.md`
- 接入概述：`pages/overview.md`
- 发送消息：`pages/send-message.md`
- 接收消息和事件：`pages/receive-message-event.md`
- 回调配置（企微共用）：`pages/callback-config.md`
- access_token（企微共用）：`pages/access-token.md`
- 客服账号：`pages/account-list.md`、`account-add.md`、`account-delete.md`、`account-update.md`、`account-link.md`
- 欢迎语/撤回：`pages/welcome-message.md`、`pages/recall-message.md`
- 客户/企业状态：`pages/customer-info.md`、`pages/corp-status.md`
- 入口：`pages/app-jump.md`、`pages/miniprogram-open.md`
- 素材/错误码：`pages/material.md`、`pages/error-codes.md`
