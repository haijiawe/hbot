# 微信公众号 / 服务号

来源：微信公众平台官方文档（`https://developers.weixin.qq.com/doc/subscription/`）、`references/wechat-mp-docs/`。日期：2026-12-01。

## 1. 平台定位与 HBot 边界

公众号（订阅号）和服务号共用公众平台服务端 API，但接口权限、可调用账号类型和认证要求不同；具体接口页的“适用范围”必须逐项核对，不能按“公众号能调”一概而论。

**HBot 当前没有 `wechat_mp` 适配器。** `crates/hbot-rpc/src/app/runtime/mod.rs` 的 `PLATFORMS` 只有 `qq_official`、`feishu`、`telegram`、`discord`、`dingtalk`、`wecom`、`onebot11`、`webhook`、`local`、`custom`。因此：

- 不能通过改 `bots.json` 的 `platform` 字段直接跑公众号 Bot；
- 本文是官方协议、接入设计和适配器实现依据，不是“HBot 已支持”的声明；
- 真要在 HBot 里跑，需要新增 `wechat_mp` 平台、`PlatformRouter` 分支、入站回调服务和出站 sender，并补测试与真实凭据验收。

公众号客服消息（`/cgi-bin/message/custom/send`）和**微信客服**（`qyapi.weixin.qq.com/cgi-bin/kf/*`）是两套产品。微信客服见 `wechat-kf.md`，不要把两者的 `access_token`、收件人 ID 和接口混用。

## 2. 接入形态

公众号是**公网 HTTP 回调 + XML**：

1. 在「微信开发者平台 - 我的业务 - 公众号 - 消息与事件推送」填写服务器 URL、Token、EncodingAESKey，选择明文/兼容/安全模式。
2. 微信服务器先发 GET 验证 URL；验证通过后，用户消息和事件以 POST XML 推到该 URL。
3. 开发者可以在 5 秒内返回被动回复 XML；超时或返回空串/`success` 后，改用客服消息接口异步发送。

配置约束：

- URL 必须以 `http://` 或 `https://` 开头，分别对应 80/443 端口。
- 数据格式仅支持 XML。
- 默认是明文模式；兼容模式同时带明文和密文，包体约 3 倍；安全模式只带密文，推荐生产使用。
- 启用服务器配置后，公众号后台设置的自动回复和自定义菜单会失效，业务逻辑转到开发者服务器。

`bots.json` 目前不存在对应平台字段。若新增适配器，建议的最小连接字段是：

```json
{
  "platform": "wechat_mp",
  "appId": "公众号 AppID",
  "clientSecret": "公众号 AppSecret",
  "token": "服务器配置 Token",
  "encryptKey": "43 位 EncodingAESKey",
  "port": 8083,
  "path": "/wechat/mp/events"
}
```

`safeMode` 不能只靠字段猜，必须和后台选择的模式一致；明文模式不要尝试解密。

## 3. URL 验证（GET）

微信服务器发送：

```http
GET /wechat/mp/events?signature=...&timestamp=...&nonce=...&echostr=...
```

校验步骤：

1. 将 `token`、`timestamp`、`nonce` 三个字符串按字典序排序；
2. 拼接成一个字符串；
3. 做 SHA-1，得到 hex；
4. 与 `signature` 比较，相等则认为请求来自微信；
5. **原样返回 `echostr`**，不要加引号、JSON、BOM 或换行。

公众号的 URL 验证不使用 `msg_signature`；`msg_signature` 是安全模式下 POST 消息体的签名。

## 4. 消息加解密（安全模式）

### 4.1 入站签名

安全模式 POST 的 URL 会多出：

- `encrypt_type=aes`
- `msg_signature`
- `openid`（部分场景）

请求体是加密信封：

```xml
<xml>
  <ToUserName><![CDATA[gh_xxx]]></ToUserName>
  <Encrypt><![CDATA[base64...]]></Encrypt>
</xml>
```

`msg_signature = sha1(sort(token, timestamp, nonce, Encrypt))`，取 hex。**安全模式不要用 `signature` 验 body**。

### 4.2 解密

- `AESKey = Base64_Decode(EncodingAESKey + "=")`，得到 32 字节；
- `Encrypt` 先 Base64 解码；
- AES-256-CBC 解密，IV = `AESKey` 前 16 字节；
- PKCS#7 填充，块大小 32 字节；
- 明文结构：`random(16B) + msg_len(4B，网络字节序) + msg + appid`；
- 必须校验尾部 `appid` 与当前公众号 AppID 一致，防跨账号重放。

### 4.3 被动回复加密

安全模式下被动回复也要加密：

1. 构造 `random(16B) + msg_len(4B) + msg + appid`；
2. AES-256-CBC 加密，PKCS#7 填充；
3. Base64 得到 `Encrypt`；
4. `MsgSignature = sha1(sort(token, timestamp, nonce, Encrypt))`；
5. 返回加密信封：

```xml
<xml>
  <Encrypt><![CDATA[base64...]]></Encrypt>
  <MsgSignature><![CDATA[hex]]></MsgSignature>
  <TimeStamp>1700000000</TimeStamp>
  <Nonce><![CDATA[nonce]]></Nonce>
</xml>
```

`Nonce` 可以回填入站 URL 的 `nonce`；`TimeStamp` 用当前秒级时间戳。

## 5. 入站消息与事件

### 5.1 普通消息

用户给公众号发消息时，微信 POST XML。公共字段：

| 字段 | 说明 |
|---|---|
| `ToUserName` | 开发者微信号（公众号原始 ID / gh_xxx） |
| `FromUserName` | 发送方 OpenID；同一用户对同一公众号唯一 |
| `CreateTime` | 秒级时间戳 |
| `MsgType` | `text` / `image` / `voice` / `video` / `shortvideo` / `location` / `link` |
| `MsgId` | 64 位整型消息 ID，有则优先用于排重 |
| `MsgDataId` / `Idx` | 来自文章的消息才有 |

按 `MsgType` 取内容字段：

- `text`：`Content`
- `image`：`PicUrl`、`MediaId`
- `voice`：`MediaId`、`Format`、`MediaId16K`
- `video` / `shortvideo`：`MediaId`、`ThumbMediaId`
- `location`：`Location_X`、`Location_Y`、`Scale`、`Label`
- `link`：`Title`、`Description`、`Url`

纯图片消息没有 `Content`，归一化时文本应为空串，不要塞 `[图片]` 后当作用户原话。

### 5.2 事件

`MsgType=event`，按 `Event` 分流：

- `subscribe` / `unsubscribe`：关注/取关；
- `SCAN`：已关注用户扫码；
- `LOCATION`：上报地理位置；
- `CLICK`：点击 `click` 菜单，`EventKey` 是菜单 key；
- `VIEW`：点击跳转链接菜单，`EventKey` 是 URL，可能带 `MenuID`；
- `scancode_push` / `scancode_waitmsg` / `pic_sysphoto` / `pic_photo_or_album` / `pic_weixin` / `location_select`：菜单拉起对应能力；
- `view_miniprogram`：点击跳小程序菜单。

菜单事件和普通消息一样可以被被动回复；但“点击菜单”触发的客服消息额度是 3 条/1 分钟，不是 48 小时 5 条。

### 5.3 超时、重试与排重

- 微信服务器 5 秒内收不到响应会断开并重试，总共 3 次；
- 不能保证 5 秒内处理完，就直接返回 `success` 或空串，微信不会重试；
- 有 `MsgId` 的消息用 `MsgId` 排重；
- 事件没有 `MsgId`，用 `FromUserName + CreateTime` 排重；
- 返回 JSON 或异常 XML 会导致用户看到“该公众号暂时无法提供服务”。

## 6. 被动回复

被动回复不是独立接口，而是对 POST 的同步响应。支持文本、图片、语音、视频、音乐、图文。

公共字段：

| 字段 | 说明 |
|---|---|
| `ToUserName` | 收到的 `FromUserName`（用户 OpenID） |
| `FromUserName` | 收到的 `ToUserName`（公众号） |
| `CreateTime` | 秒级时间戳 |
| `MsgType` | `text` / `image` / `voice` / `video` / `music` / `news` |

类型字段：

- 文本：`Content`，支持换行；
- 图片/语音：`MediaId`；
- 视频：`MediaId`、`Title`、`Description`；
- 音乐：`Title`、`Description`、`MusicURL`、`HQMusicUrl`、`ThumbMediaId`；
- 图文：`ArticleCount`、`Articles`（`Title`、`Description`、`PicUrl`、`Url`）。用户发文本/图片/语音/视频/图文/位置时只能回 1 条图文；其他场景最多 8 条。

回复图片/语音/视频前，必须先通过素材管理上传拿到 `MediaId`；不支持 GIF 动图。

## 7. 客服消息（异步主动发送）

适用于人工客服、模型耗时超过 5 秒、或需要在被动回复之外补发消息。

```http
POST https://api.weixin.qq.com/cgi-bin/message/custom/send?access_token=ACCESS_TOKEN
Content-Type: application/json
```

请求体：

```json
{
  "touser": "OPENID",
  "msgtype": "text",
  "text": { "content": "pong" }
}
```

`touser` 是用户 OpenID，不是公众号 ID。

触发场景与额度：

| 用户动作 | 可下发条数 | 有效期 |
|---|---:|---|
| 用户发送消息 | 5 | 48 小时 |
| 点击自定义菜单（仅 click / scancode_push / scancode_waitmsg） | 3 | 1 分钟 |
| 关注公众号 | 3 | 1 分钟 |
| 扫描二维码 | 3 | 1 分钟 |

要点：

- 客服消息接口只对已认证的公众号/服务号开放（官方适用范围写“仅认证”）；
- 支持 `text`、`image`、`voice`、`video`、`music`、`news`、`mpnews`、`mpnewsarticle`、`msgmenu`、`wxcard`、`miniprogrampage` 等类型；`mpnews` 已废弃，优先 `mpnewsarticle`；
- 可以带 `customservice.kf_account` 指定客服账号身份；
- 返回 `errcode != 0` 必须报错，不能当成功；
- 客服消息不受被动回复加解密影响，走 HTTPS JSON 明文（可另做传输层加密）。

## 8. Access Token

推荐稳定版：

```http
POST https://api.weixin.qq.com/cgi-bin/stable_token
Content-Type: application/json

{
  "grant_type": "client_credential",
  "appid": "APPID",
  "secret": "APPSECRET"
}
```

返回：

```json
{ "access_token": "ACCESS_TOKEN", "expires_in": 7200 }
```

要点：

- 普通模式有效期内重复调用不会换 token，平台会提前 5 分钟更新；
- `force_refresh=true` 会让旧 token 立即失效，每天限 20 次且间隔至少 30 秒；
- 稳定版与旧版 `GET /cgi-bin/token` 的 token 完全隔离，不能混用；
- 稳定版限额：1 万次/分钟、50 万次/天；
- 旧版 `GET /cgi-bin/token` 新账号限额 2000 次/天；不要并发刷新，否则 token 互相覆盖；
- 至少预留 512 字符存储；缓存到过期前，不要每次请求都取。

## 9. 自定义菜单

创建：

```http
POST https://api.weixin.qq.com/cgi-bin/menu/create?access_token=ACCESS_TOKEN
Content-Type: application/json

{
  "button": [
    { "type": "click", "name": "帮助", "key": "help" },
    { "type": "view", "name": "官网", "url": "https://example.com" }
  ]
}
```

常用端点：

- 查询：`GET /cgi-bin/menu/get`
- 删除：`GET /cgi-bin/menu/delete`
- 获取当前自定义菜单配置：`GET /cgi-bin/get_current_selfmenu_info`

菜单类型包括 `click`、`view`、`miniprogram`、`media_id`、`article_id`、`scancode_push`、`scancode_waitmsg`、`pic_sysphoto`、`pic_photo_or_album`、`pic_weixin`、`location_select` 等。一级菜单最多 3 个，二级最多 5 个；具体限制以创建接口页为准。

改菜单前先 GET 备份；菜单变更对已关注用户可能有延迟，需要客户端重进验证。

## 10. 素材与用户

临时素材：

- 上传：`POST https://api.weixin.qq.com/cgi-bin/media/upload?access_token=...&type=image|voice|video|thumb`，multipart `media`；
- 下载：`GET https://api.weixin.qq.com/cgi-bin/media/get?access_token=...&media_id=...`。

永久素材：

- 新增：`POST /cgi-bin/material/add_material?access_token=...&type=...`；
- 获取：`POST /cgi-bin/material/get_material`；
- 删除：`POST /cgi-bin/material/del_material`；
- 列表：`POST /cgi-bin/material/batchget_material`。

用户信息：

- `GET /cgi-bin/user/info?access_token=...&openid=...&lang=zh_CN`；
- `GET /cgi-bin/user/get?access_token=...` 获取关注者列表；
- UnionID 需要公众号绑定微信开放平台，且用户已关注/授权；不要假设每个 OpenID 都有 UnionID。

## 11. 限额、错误与排障

- 限额错误：`{"errcode":45009,"errmsg":"api freq out of limit"}`；
- 每分钟超限常见 `45011`；IP 不在白名单是 `40164`；
- 新账号各接口日限额见 `pages/api-limit.md`，粉丝量提升后部分接口额度会提高，以 MP 后台为准；
- 每月有 10 次配额清零机会，不要拿清零当重试策略；
- `40001` 通常是 AppSecret 错或 token 不是当前公众号的；`40013` 是 AppID 错；`40125` 是 secret 错；
- 安全模式解密失败优先查：EncodingAESKey 是否 43 位、是否补 `=`、IV 是否取前 16 字节、尾部 AppID 是否匹配。

## 12. 新增 HBot 适配器的落地顺序

1. 在 `PLATFORMS` 加 `wechat_mp`，补 `PlatformRouter` 和 `bots.json` 校验；
2. 起 HTTP 服务：GET 验签返回 `echostr`；POST 按模式验签/解密；
3. 入站归一化：`FromUserName` → `senderId`，`MsgId` → `externalId`，`MsgType` → 文本/媒体元数据；`MsgType=event` 走事件分支；
4. 被动回复先只做文本 XML；5 秒预算内返回，超时就回 `success` 并转异步；
5. 出站客服消息：稳定版 token 缓存、`touser` 用 OpenID、`errcode` 检查；
6. 再补素材上传、图片/语音/视频、菜单同步；
7. 真实公众号回调至少 1 条入站 + 1 条出站，记录 `state=sent`；没有真实回调证据不算接通。

## 13. 官方文档地图

- 总索引：`references/wechat-mp-docs/INDEX.md`
- 接入与推送：`pages/overview.md`、`quickstart.md`、`push-overview.md`、`push-encryption.md`
- 入站：`message-receive.md`、`event-receive.md`
- 被动回复：`message-passive-reply.md`
- 客服消息：`kf-message.md`、`kf-forwarding.md`、`api-kf-send.md`、`api-kf-typing.md`
- Token：`api-access-token.md`、`api-stable-token.md`
- 菜单：`menu.md`、`menu-event.md`、`api-menu-create.md`
- 素材/用户：`asset.md`、`api-upload-temp-media.md`、`api-add-material.md`、`api-get-material.md`、`api-user-info.md`、`user-unionid.md`
- 限额/排查：`api-limit.md`、`api-warn.md`、`api-call.md`

已知缺口：`api-kf-list.md`、`api-kf-add.md` 对应的官方 `.md` URL 返回 404，快照未收录；客服账号列表/添加的实际路径以 `kf-message.md` 的接口表为准，不要凭文件名补全字段。
