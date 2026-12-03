---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/event/interaction_create.html
title: 互动事件
last_updated: 11/27/2026, 3:40:05 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 互动事件

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/event/interaction_create.html
> 官方“上次更新”：11/27/2026, 3:40:05 PM

用户与机器人的互动操作触发此事件，包括消息按钮点击、快捷菜单回调、消息反馈、清空会话、进出故事集、切换模型、用户/群授权等。 收到事件后需调用 PUT /interactions/{interaction\_id} 接口回应，否则客户端会一直 loading 直到超时。

仅 type=11（消息按钮）和 type=12（快捷菜单）需要调用 PUT /interactions/{interaction\_id} 回应；其他类型（消息反馈、清空会话、进出故事集、切换模型、授权等）无需回应。同一 interaction\_id 只能回应一次，超时后失效。

## 事件

| 字段 | 值 |
| --- | --- |
| 事件名 | INTERACTION\_CREATE |
| Intent | INTERACTION (1<<26) |

### 事件体

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 事件 ID，用于被动消息发送和互动回调 |
| type | integer | 互动类型 11 - 消息按钮回调（INLINE\_KEYBOARD）：用户点击消息中的内联键盘按钮 12 - 单聊快捷菜单回调（CALLBACK\_COMMAND）：用户点击单聊场景下的自定义菜单 13 - 消息反馈（MESSAGE\_FEEDBACK）：用户对智能体消息进行点赞/点踩反馈 |
| scene | string | 事件发生场景。c2c=单聊, group=群聊, guild=频道 |
| chat\_type | integer | 聊天场景。0=频道, 1=群聊, 2=单聊 |
| timestamp | string | 触发时间，RFC3339 格式 |
| guild\_id | string | 频道 OpenID（仅频道场景有值） |
| channel\_id | string | 子频道 OpenID（仅频道场景有值） |
| user\_openid | string | 用户 OpenID（仅单聊场景有值） |
| group\_openid | string | 群 OpenID（仅群聊场景有值） |
| group\_member\_openid | string | 群成员 OpenID（仅群聊场景有值） |
| data | [InteractionData](#schema-interactiondata) | 互动数据 |
| version | integer | 版本号，默认 1 |
| application\_id | string | 机器人 AppID |

**InteractionData**

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| type | integer | 互动数据类型，与外层 type 含义一致。11=消息按钮点击, 12=快捷菜单点击, 13=消息反馈点击, 14=清空会话点击, 15=故事集点击, 16=切换模型点击 |
| resolved | [InteractionResolved](#schema-interactionresolved) | 解析后的互动数据 |

**InteractionResolved**

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| button\_data | string | 按钮的 data 字段值（发送消息按钮时设置）；消息反馈场景下为回调数据 |
| button\_id | string | 按钮的 id 字段值（发送消息按钮时设置） |
| user\_id | string | 操作用户 ID（仅频道场景有值） |
| feature\_id | string | 功能 ID（仅快捷菜单有值，管理端设置） |
| message\_id | string | 操作的消息 ID（频道场景为消息 OpenID；消息反馈场景为机器人消息 ID） |
| feedback\_opt | string | 反馈选项（仅 type=13 消息反馈）。LIKE=点赞, UNLIKE=点踩 |
| checked | integer | 反馈选项是否选中（仅 type=13 消息反馈） |
| action | string | 操作类型（type=15 故事集：ENTER\_STORY=进入, QUIT\_STORY=退出；type=16 切换模型：对应操作动作） |
| message\_scene | [InteractionMessageScene](#schema-interactionmessagescene) | 消息场景信息（仅 type=13 消息反馈） |
| authorize\_data | [AuthorizeData](#schema-authorizedata) | 授权数据（仅 type=18/19 用户/群授权事件） |

**InteractionMessageScene**

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| ext | \[\]string | 扩展信息键值对列表，如 "disable\_net\_search=1" 表示关闭联网搜索 |

**AuthorizeData**

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| opt\_scene | string | 授权操作场景。setting=资料页设置, dialog=弹窗授权 |
| scope | string | 授权范围。c2c\_push=C2C 主动消息推送, group\_push=群主动消息推送 |

### 事件示例

**示例1**

**示例2**

**示例3**
