# 企业微信（WeCom 应用消息）

来源：企业微信开发者文档（`https://developer.work.weixin.qq.com/document/`）、`crates/hbot-adapters/src/platforms/wecom/mod.rs`。日期：2026-12-01。

## 1. 接入方式

企业微信应用消息是**公网 HTTP 回调 + AES 加密 XML**：

- 后台「接收消息服务器配置」填 URL、Token、EncodingAESKey；
- 本机监听 `port` + `path`（默认 `/wecom/events`）；
- 验证 URL 走 GET，收消息走 POST。

`bots.json`：

```json
{
  "platform": "wecom",
  "appId": "企业 CorpID",
  "clientSecret": "应用 Secret",
  "token": "回调 Token",
  "agentId": 1000002,
  "encryptKey": "43 位 EncodingAESKey",
  "port": 8082,
  "path": "/wecom/events"
}
```

`agentId` 必须是**整数**，不是字符串。

## 2. URL 验证

```http
GET /wecom/events?msg_signature=...&timestamp=...&nonce=...&echostr=...
```

步骤：校验 `msg_signature = sha1(sort(token, timestamp, nonce, echostr))`，AES 解密 `echostr`，**原样返回明文**（不要加引号/JSON）。

## 3. 加解密

- `EncodingAESKey` 43 字符，base64 解码（补 `=`）得到 32 字节 AES key。
- AES-256-CBC，IV = key 前 16 字节。
- 明文结构：`random(16B) + msg_len(4B 大端) + msg + corp_id`。
- PKCS#7 填充（块 32 字节）。
- 签名：`sha1(sort(token, timestamp, nonce, encrypt))`，取 hex。
- 解密后必须校验尾部 `corp_id` 与配置一致，防跨企业重放。

POST body：

```xml
<xml>
  <ToUserName><![CDATA[corp]]></ToUserName>
  <Encrypt><![CDATA[base64...]]></Encrypt>
  <AgentID><![CDATA[1000002]]></AgentID>
</xml>
```

解密后的消息：

```xml
<xml>
  <ToUserName><![CDATA[corp]]></ToUserName>
  <FromUserName><![CDATA[userid]]></FromUserName>
  <CreateTime>1700000000</CreateTime>
  <MsgType><![CDATA[text]]></MsgType>
  <Content><![CDATA[ 你好 ]]></Content>
  <MsgId>123456789</MsgId>
  <AgentID>1000002</AgentID>
</xml>
```

群聊消息可能带 `<ChatId>`；有 `ChatId` 判 group，否则 private。非 `MsgType=text` 当前直接跳过。

**先回 `success`**（HTTP 200 纯文本），再出站；不要在回调里等模型长任务。

## 4. 出站

取 token：

```http
GET /cgi-bin/gettoken?corpid=<CorpID>&corpsecret=<Secret>
```

返回 `access_token` / `expires_in`（秒），缓存到过期前。

单聊：

```http
POST /cgi-bin/message/send?access_token=<token>
{
  "touser": "<FromUserName>",
  "msgtype": "text",
  "agentid": 1000002,
  "safe": 0,
  "text": { "content": "pong" }
}
```

群聊：

```http
POST /cgi-bin/appchat/send?access_token=<token>
{
  "chatid": "<ChatId>",
  "msgtype": "text",
  "text": { "content": "pong" }
}
```

要点：

- 单聊 `touser` 用 `FromUserName`（企业成员 UserID），不是会话 id。
- 群聊 `chatid` 用 `ChatId`；应用群聊要先通过 `appchat/create` 建过。
- 企业微信应用消息**没有消息级引用字段**；不要伪造 `reply_to`。
- 返回 `errcode != 0` 要报 `errmsg`，不要当成功。

## 5. 图片 / 文件

```http
POST /cgi-bin/media/upload?access_token=<token>&type=image
Content-Type: multipart/form-data

media=@a.png
```

`type` 取 `image` / `file`（语音 `voice`、视频 `video`）。返回 `media_id`。发送：

```json
{"touser":"userid","msgtype":"image","agentid":1000002,"image":{"media_id":"..."}}
```

文件同理 `msgtype=file`，`file.media_id`。

## 6. 常见错误

| 现象 | 根因 | 处理 |
|---|---|---|
| URL 验证失败 | `echostr` 没解密/签名排序错 | 按 `sort(token,timestamp,nonce,encrypt)` 算 sha1；返回明文 |
| 回调解密失败 | EncodingAESKey 没补 `=` 或 IV 取错 | base64 解码 43 字符；IV = key[0..16] |
| 回调超时重试 | 在回调里做长任务 | 先回 `success`，异步出站 |
| 单聊发不出 | `touser` 用了 ChatId/会话 id | 用 `FromUserName` |
| 群聊发不出 | 没建应用群聊 | 先 `appchat/create`；或改单聊 |
| `agentId` 校验失败 | 传了字符串 | `bots.json` 里写整数 |

## 7. 官方文档

- 接收消息与事件：`https://developer.work.weixin.qq.com/document/path/90930`
- 加解密方案：`https://developer.work.weixin.qq.com/document/path/90968`
- 发送应用消息：`https://developer.work.weixin.qq.com/document/path/90236`
- 上传临时素材：`https://developer.work.weixin.qq.com/document/path/90253`
- 应用群聊：`https://developer.work.weixin.qq.com/document/path/90245`

## 8. HBot 边界

- 回调支持 GET 验证 + POST 加密 XML；签名、AES、CorpID 校验都在适配器。
- 入站只归一化 `MsgType=text`；图片/语音/视频等跳过，保留原始 payload。
- 出站文本、图片、文件；群聊走 `appchat/send`，单聊走 `message/send`。
- 群管只支持 `kick`：`appchat/update` 的 `del_user_list`，且只能操作本应用创建、应用可见范围为根部门的群聊；禁言、撤回、改名片、设管理员、全员禁言、头衔、入群审批均无对应接口，运行时明确 `HBOT_GROUP_UNSUPPORTED`。
- 真实验收至少 URL 验证 + 一条真实单聊；群聊需要先建应用群，踢人还需要应用群与成员 userid。
