# 抖音开放平台（IM 客服 / 私信）

来源：抖音开放平台官方文档（`https://developer.open-douyin.com/docs/resource/...`）、`references/douyin-docs/`。日期：2026-12-01。

## 1. 先分清四件事

抖音没有一条“万能私信 API”。官方开放面至少分成四层，接入前必须先确认自己属于哪一层：

| 能力 | 形态 | 能否新接入 | 关键限制 |
|---|---|---|---|
| 抖音 IM 客服 | 小程序客服工作台（网页端），不是 Bot API | 已上线企业主体小程序可开通 | 个人主体不支持；客服在 `life-im.douyin.com` 网页接待 |
| 客服私信（客服消息） | Webhook + `im/send/customer/service/msg/` | 需 `im.customer.message` 权限 | 只能回复用户咨询；只能发支付链接/支付成功气泡 |
| 小程序私信/群管理 | Webhook + `im/send/msg/` | **新增小程序无法开通**；存量应用可申请 | `im.direct_message`；需要经营者授权 |
| 主动私信 | 企业机构账号 + 用户授权 | 企业主体小程序可申请 | 用户授权后每日 1 次、每次 1~3 条、每日最多触达 5000 人 |

最容易犯的错：把“抖音 IM 客服”当成可编程 Bot，或把 `service-message` 当成通用文本客服接口。两者都不成立。

**HBot 当前没有 `douyin` 适配器。** `PLATFORMS` 只有 `qq_official`、`feishu`、`telegram`、`discord`、`dingtalk`、`wecom`、`onebot11`、`webhook`、`local`、`custom`。本文是官方协议和接入设计，不是“HBot 已支持”的声明；改 `bots.json` 不能直接跑抖音 Bot。

## 2. 抖音 IM 客服（小程序）

官方提供三种客服能力：

- **抖音 IM 客服**：基于抖音 IM，开通后在抖音客服服务平台网页端多客服管理、网页回复；适用于抖音/抖音极速版经营、没有自建客服系统的开发者；
- **抖音来客 IM 客服**：仅抖音生活服务商家，接入来客组件后与生活服务原生客服打通；
- **平台客服**：抖音官方客服接线，仅特定行业/类目。

抖音 IM 客服的开通条件：

1. 已上线企业主体小程序，个人主体不支持；
2. 控制台「能力 > 互动能力 > 消息管理 > 客服管理」开启「抖音IM客服」；
3. 绑定客服主管抖音号，扫码授权；
4. 小程序内加客服按钮组件，按钮绑定客服主管；
5. 客服在 `https://life-im.douyin.com/cs/login` 扫码登录并置为在线。

这条路**没有开放“机器人直接收发消息”的 OpenAPI**：会话在抖音客服工作台里，官方文档给的是客服工作台的操作能力（转接、关闭、常用语、自动回复、数据看板），不是给开发者一个 webhook 收所有客服消息。若要做自动回复 Bot，只能评估下面的私信/客服私信能力，不能假装 IM 客服有 Bot API。

## 3. 客服私信：service-message

官方页面标题是「抖音 IM 客服私信能力」，正文明确“该接口用于发送客服消息”，但能力范围极窄。

### 3.1 接口

```http
POST https://open.douyin.com/im/send/customer/service/msg/?open_id=<客服号 open_id>
Content-Type: application/json
access-token: <client_token>
```

- Scope：`im.customer.message`
- 权限要求：不需要用户授权
- `access-token` 是 `client_token`，不是 `/oauth/access_token/` 的经营者 token
- Query `open_id`：客服私信 webhook 能力里的 `sp_uid`，即客服号 openId

Body：

| 字段 | 必填 | 说明 |
|---|---|---|
| `conversion_id` | 是 | 客服私信 webhook 的 `conversation_short_id`，会话 ID |
| `send_url` | 是 | 支付链接；官方字段表写“否”，但描述写“必传”，按必传处理 |
| `to_user_id` | 是 | 用户的 openid，来自 webhook 的 `customer_uid` |
| `msg_type` | 是 | `1` 发送支付链接，`2` 发送支付成功 |

示例：

```json
{
  "conversion_id": "@4F9R0vKUDsthbXTzOI1qGaD6umLoPvqCO5R5rwygKlMWZ/n73njbQGAsjAv/6TcHHiGVs3/DCjtHNt3ax3IzRw==",
  "send_url": "sslocal://webcast_webview?...",
  "to_user_id": "9eMmlmrIzcr-i96V",
  "msg_type": 2
}
```

### 3.2 使用限制

- **仅支持回复用户咨询**；
- 开发者必须先配置接收 webhook 的能力，在收到 webhook 事件后才能回复；
- 目前支持发送气泡，`msg_type` 只有支付链接/支付成功两种；
- 不能拿它发通用文本、图片、菜单或任意客服消息；
- 错误码：`2100004` 内部服务错误、`2100005` 参数错误、`2121000` IM 服务错误、`2121001` 入参校验失败、`2121003` 收发方填写错误、`2121004` 收发方无权限、`2121005` 链接不合法、`2121006` 客服号未授权。

如果需求是“用户问一句，Bot 回一句文本”，`service-message` 不满足；不要照这个接口编一个 `content` 字段。

## 4. 私信事件模型

### 4.1 接收私信消息

事件：`im_receive_msg`（收到用户私信）、`im_send_msg`（发出私信）。

公共字段：

| 字段 | 说明 |
|---|---|
| `event` | `im_receive_msg` / `im_send_msg` |
| `from_user_id` | 发送方 open_id |
| `to_user_id` | 接收方 open_id |
| `client_key` | 小程序 app_id |
| `log_id` | 排查用日志 ID |
| `content` | 消息结构体 |

`content` 关键字段：

- `conversation_short_id`：会话 ID，出站 `conversion_id` / `conversation_id` 用它；
- `server_message_id`：消息 ID，回复时作为 `msg_id`，有效期 24 小时；
- `conversation_type`：`1` 私聊；
- `message_type`：`text`、`image`、`user_local_image`、`emoji`、`video`、`user_local_video`、`retain_consult_card`、`other`；
- `source`：通过发送接口发出时是具体 clientkey，端上主动发送为空；
- `create_time`：13 位毫秒时间戳；
- `user_infos`：双方 `open_id`、昵称、头像；
- `index`：会话内消息索引，逐条递增，用于已读匹配。

文本消息示例：

```json
{
  "event": "im_receive_msg",
  "client_key": "asdfavetgbvasf",
  "from_user_id": "ac6479a5-d7a6-4018-84be-c29bfc00000",
  "to_user_id": "aaa-7ae0-4399-914a-5eb1df5861ba",
  "content": {
    "conversation_short_id": "@c29bfc000+...==",
    "server_message_id": "@c29bfc000+...==",
    "conversation_type": 1,
    "create_time": 1656571939562,
    "message_type": "text",
    "text": "你好，抖音",
    "index": "1672502407220000"
  }
}
```

要点：

- `content` 在不同文档里可能是对象，也可能被序列化成字符串；实现要兼容两种；
- 本地图片/视频（`user_local_image`、`user_local_video`）只给消息 ID，要再调「获取消息中的多媒体资源」拿 URL；
- 留资卡片 `retain_consult_card` 有空白态/完成态，完成态带 `card_data`；
- 私信能力对**新增小程序不开放**；存量应用要在开发者后台「设置 - 关联设置 - 抖音号管理」为小程序经营者申请「小程序私信能力」。不要承诺新小程序一定能开通。

### 4.2 进入私信会话页

事件：`im_enter_direct_msg`。

关键字段：`conversation_short_id`、`server_message_id`、`conversation_type`、`scene_type`（3 视频页、4 主页、5 消息页、6 直播页、100 其他）、`create_time`、`user_infos`、`data-im-extra`、`query`、`path`、广告信息。

同样受“新增小程序无法开通”限制，存量应用需申请小程序私信能力。

### 4.3 已读与撤回

- `im_message_read`：`conversation_short_id`、`index`、`read_open_id`；一次读多条只回调最新一条，要用 `index` 和之前的消息匹配；
- `im_recall_msg`：只给 `server_message_id`，要和之前的私信消息关联；
- 两者都按 `from_user_id` / `to_user_id` 区分是 A 端还是 B 端授权；未授权的一方收不到事件。

### 4.4 主动授权

事件：`im_authorize`。

- 用户在 button 组件授权弹窗同意后触发；
- `content` 是字符串化 JSON，包含 `create_time`、`expire_time`、`update_time`、`operation_type`（1 新增、2 更新）、`auth_status`（1 授权中、2 未授权）、`source`（`im.direct_message.bind`）、`extra`、`log_id`；
- 订阅路径：开发者平台 - 控制台 - 小程序 - 开发 - 开发配置 - webhooks 订阅 `im_authorize`；
- 授权不是永久：有 `expire_time`，出站前要检查状态和过期时间。

### 4.5 企业号 / DOP 事件

`references/douyin-docs/pages/enterprise-event-list.md` 记录 DOP 侧事件：

- `im_receive_msg`、`im_send_msg`、`im_enter_direct_msg`
- `im_group_receive_msg`、`im_group_send_msg`
- `enter_group_audit_change`、`group_fans_event`
- 需要 `im.direct_message` 或 `im.group_fans.create_list` 等 scope

统一结构：

```json
{
  "event": "",
  "from_user_id": "",
  "to_user_id": "",
  "client_key": "",
  "content": {}
}
```

`from_user_id` 即 open_id。不同事件 `content` 结构不同，不要只按一个 schema 解析。

## 5. 企业号 / 存量私信发送

### 5.1 官方现状

- 「企业私信（内测结束暂不开放）」：官方搜索快照标题如此；`message-solution` 页面当前 404；
- `clue-component-open` 正文明确：**“私信能力已不支持新增准入，相关能力申请不用提单”**；
- 当前开放用户范围是线索投广商家，后续才可能逐步拓展；
- 所以只能把它写成**存量能力**，不能承诺新接入。

### 5.2 接口

`enterprise-leads-im.md` 给出了完整的 `im/send/msg/` 接口：

```http
POST https://open.douyin.com/im/send/msg/?open_id=<用户 open_id>
Content-Type: application/json
access-token: <经营者授权 access_token>
```

- Scope：`im.direct_message`
- `access-token` 来自 `/oauth/access_token/`，需要经营者授权；不是 `client_token`
- Query `open_id`：用户唯一标志

Body：

| 字段 | 必填 | 说明 |
|---|---|---|
| `msg_id` | 场景一/二必传 | 来自 `im_receive_msg` 或 `im_enter_direct_msg` 的 `server_message_id`，24 小时有效 |
| `conversation_id` | 场景一/二必传 | 来自 `content.conversation_short_id`，长期有效 |
| `to_user_id` | 是 | 接收方 open_id |
| `content` | 场景一/二必传 | 消息体，`{"msg_type":1,"text":{"text":"文本消息"}}` |
| `scene` | 是 | `im_reply_msg`（默认回复）、`im_enter_direct_msg`（进入会话）、`im_b2b_direct_message`（B2B）、`im_authorize_message`（主动私信持续触达） |
| `content_list` | 场景三/四必传 | 最多 3 条；场景三必须含一条小程序卡片 |
| `channel` | 否 | 1 人工、2 智能客服、3 自动消息 |

文本示例：

```json
{
  "msg_id": "@9VxXw...==",
  "conversation_id": "@9fdVx...==",
  "to_user_id": "0da22181-d833-447f1241",
  "scene": "im_reply_msg",
  "channel": 1,
  "content": {
    "msg_type": 1,
    "text": { "text": "你好" }
  }
}
```

`msg_type` 除 1 文本外，还有图片、视频、留资卡片、群邀请卡片、小程序引导卡片、小程序券、主动私信卡片、问题引导卡、线索组件等；`clue-component-open` 额外列出 20/21/16/22/23/24/25/40 等组件类型。字段以该页为准，不要凭 `service-message` 的 `msg_type` 复用。

### 5.3 `send-message` 页面为空

官方「发送私信消息」页面在本次快照中正文只有“接口说明 暂无 / 基本信息 / 暂无数据 / 请求参数 / 响应参数”，**不能据此补全通用文本私信接口**。

因此：

- 不要把搜索摘要当全文；
- 不要虚构 `/im/send/msg/` 之外的“通用发送”端点；
- 可以引用 `enterprise-leads-im.md` 的 `im/send/msg/` 作为存量能力依据，但必须同时写明“不支持新增准入”。

## 6. 主动私信

官方「主动私信」能力：

- 小程序开发者只能代替已绑定的**企业机构账号**发送；
- 用户要完成主动私信授权（button 组件、免研组件、私信授权卡片、会话底部快捷入口等）；
- 授权后每日可发送 1 次，每次 1~3 条，每日最多触达 5000 人；
- 消息不折叠，进消息页一级列表，有站外/站内 push；
- 支持文字、图片（仅互关后）、小程序引导卡片、小程序券、主动私信授权卡；
- 接入前提：已上线企业主体小程序、绑定企业机构账号、开通「主动授权私信组件」和「小程序私信/群管理」；
- 需要订阅 `im_authorize` webhook；
- 发送接口仍走 `im/send/msg/` 的 `scene=im_authorize_message`（存量准入能力），不是 `service-message`。

不要把“主动私信”理解成“拿到 client_token 就能给任意用户发消息”；没有用户授权、没有企业机构账号绑定、没有私信能力准入，都发不出去。

## 7. client_token 与 access_token

### 7.1 client_token（不需要用户授权）

```http
POST https://open.douyin.com/oauth/client_token/
Content-Type: application/json

{
  "grant_type": "client_credential",
  "client_key": "ttxxxxxx",
  "client_secret": "xxxx"
}
```

返回：

```json
{
  "data": {
    "access_token": "clt.xxx",
    "expires_in": 7200,
    "error_code": 0,
    "description": ""
  },
  "message": "success"
}
```

要点：

- 有效期 2 小时；重复获取会让上一个失效，但有 5 分钟缓冲，连续获取只保留最新两个；
- 5 分钟内超过 500 次会报 `10020`；
- 正式环境不要用测试环境的 `client_key/client_secret` 取 token，否则会让线上 token 失效；
- `service-message` 用这个 token。

### 7.2 access_token（需要经营者授权）

`im/send/msg/` 用 `/oauth/access_token/` 换来的 token，需要经营者授权。它不是 `client_token`，不能混用；具体授权链路按 DOP 的账号权限文档处理。

## 8. 签名与回调验签

`signature.md` 讲的是**调用抖音 OpenAPI 时的请求签名**：

- 算法 `SHA256-RSA2048`；
- 待签名串：`HTTP方法\nURI\n时间戳\n随机串\n请求体\n`；
- Header `Byte-Authorization: SHA256-RSA2048 appid="...",nonce_str="...",timestamp="...",key_version="...",signature="..."`；
- 平台拒绝一小时前的请求；
- 应答验签用 `Byte-Timestamp`、`Byte-Nonce-Str`、`Byte-Signature` 和平台公钥。

**不要把请求签名当成 webhook 回调验签。** 本次快照没有覆盖私信 webhook 的回调签名头/验签规则；在拿到官方 Webhook 概述对应章节前，不要声称“抖音回调已验签”，也不要把 `Byte-Authorization` 套到入站回调上。

## 9. 接入设计（若新增 `douyin` 适配器）

1. `PLATFORMS` 加 `douyin`，补 `PlatformRouter`、`bots.json` 校验；先明确只支持哪条私信能力，不要把三条混成一个平台。
2. 公网 HTTPS 回调：按开发者后台配置 webhook，订阅 `im_receive_msg`、`im_send_msg`、`im_enter_direct_msg`、`im_message_read`、`im_recall_msg`、`im_authorize`。
3. 入站归一化：
   - `from_user_id` → `senderId`；
   - `conversation_short_id` → `conversationExternalId`；
   - `server_message_id` → `externalId`；
   - `message_type=text` → `ctx.text`；其他类型只保留元数据；
   - `content` 兼容对象/字符串两种。
4. 出站分两条 lane：
   - **存量企业号私信**：`im/send/msg/`，`access_token` 经营者授权，`msg_id`/`conversation_id` 来自入站，`scene=im_reply_msg`，文本 `msg_type=1`；
   - **客服私信**：`im/send/customer/service/msg/`，`client_token`，只能 `msg_type=1/2` 支付气泡，不能发通用文本。
5. 没有 `im.direct_message` 准入时，只能做客服私信支付气泡，或只做 IM 客服工作台的人工接待；不要承诺通用聊天。
6. 主动私信要先查 `im_authorize` 的 `auth_status` 和 `expire_time`，再走 `scene=im_authorize_message`；每日 1 次/1~3 条/5000 人限制必须落业务闸门。
7. 真实小程序私信至少 1 条入站 + 1 条出站，记录 `state=sent`；没有真实 webhook 证据不算接通。

## 10. 官方文档地图

- 总索引：`references/douyin-docs/INDEX.md`
- 客服私信：`pages/service-message.md`
- 客服能力介绍：`pages/customer-service-intro.md`、`douyin-im-customer-service.md`、`merchant-customer-service.md`
- 接收私信：`pages/receive-private-message.md`
- 进入会话：`pages/enter-direct-message.md`
- 已读/撤回：`pages/message-read.md`、`private-message-withdraw.md`
- 主动授权：`pages/im-authorize-webhook.md`
- 主动私信：`pages/private-message-ability.md`
- 企业号/线索私信：`pages/enterprise-leads-im.md`
- DOP 事件：`pages/enterprise-event-list.md`
- token：`pages/client-token.md`、`enterprise-client-token.md`
- 签名：`pages/signature.md`

已知缺口：

- `send-message` 页面正文为空，不能补全通用私信接口；
- `query-authorize-atatus` 正文 0；
- `proactive-message`、`douyin-laike-im-customer-service`、`basic-abilities/webhook`、DOP `message-solution`、`interaction-management/private-message/send-msg` 页面 404；
- 这些缺口要在回答里标“官方快照未覆盖”，不要用搜索摘要冒充全文。
