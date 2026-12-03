---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/event/friend_del.html
title: 用户删除好友
last_updated: 7/21/2026, 4:27:59 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 用户删除好友

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/event/friend_del.html
> 官方“上次更新”：7/21/2026, 4:27:59 PM

用户删除机器人好友时触发。

## 事件

| 字段 | 值 |
| --- | --- |
| 事件名 | FRIEND\_DEL |
| Intent | GROUP\_AND\_C2C\_EVENT (1<<25) |

### 事件体

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| timestamp | integer | 删除时间戳（Unix 秒） |
| openid | string | 用户 OpenID |
| author | [FriendAuthor](#schema-friendauthor) | 用户信息 |

**FriendAuthor**

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| union\_openid | string | 用户统一 OpenID（跨应用标识） |

### 事件示例

**用户删除好友**
