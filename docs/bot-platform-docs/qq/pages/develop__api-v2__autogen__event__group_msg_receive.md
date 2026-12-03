---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/event/group_msg_receive.html
title: 群聊消息接收开启
last_updated: 7/21/2026, 4:27:59 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 群聊消息接收开启

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/event/group_msg_receive.html
> 官方“上次更新”：7/21/2026, 4:27:59 PM

群管理员在机器人资料页操作开启通知时触发。

## 事件

| 字段 | 值 |
| --- | --- |
| 事件名 | GROUP\_MSG\_RECEIVE |
| Intent | GROUP\_AND\_C2C\_EVENT (1<<25) |

### 事件体

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| timestamp | integer | 操作时间戳（Unix 秒） |
| group\_openid | string | 群 OpenID |
| op\_member\_openid | string | 操作群成员 OpenID |

### 事件示例

**群消息接收开启**
