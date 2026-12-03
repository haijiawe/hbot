---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/event/subscribe_message_status.html
title: 订阅消息授权状态变更
last_updated: 7/21/2026, 4:27:59 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 订阅消息授权状态变更

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/event/subscribe_message_status.html
> 官方“上次更新”：7/21/2026, 4:27:59 PM

用户对订阅消息模板的授权状态发生变化时触发。 可用于判断用户是否允许/拒绝接收某个订阅消息模板。

## 事件

| 字段 | 值 |
| --- | --- |
| 事件名 | SUBSCRIBE\_MESSAGE\_STATUS |
| Intent | GROUP\_AND\_C2C\_EVENT (1<<25) |

### 事件体

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| group\_openid | string | 群 OpenID（群订阅场景时有值） |
| openid | string | 用户 OpenID（个人订阅场景时有值） |
| result | \[\][SubscribeMsgTemplateResult](#schema-subscribemsgtemplateresult) | 各模板的授权结果列表 |

**SubscribeMsgTemplateResult**

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| template\_id | integer | 平台提供的订阅模板 ID |
| custom\_template\_id | string | 自定义订阅模板 ID |
| op | integer | 用户操作。1=允许订阅, 2=拒绝订阅 |
| subscribe\_id | string | 订阅 ID，发送订阅消息时需使用 |
| subscribe\_ts | integer | 订阅操作时间戳（Unix 秒） |
| update\_ts | integer | 订阅状态最后更新时间戳（Unix 秒） |

### 事件示例

**订阅消息授权状态变更**
