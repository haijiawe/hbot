---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/event/group_member_add.html
title: 群成员加入
last_updated: 11/16/2026, 5:01:18 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 群成员加入

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/event/group_member_add.html
> 官方“上次更新”：11/16/2026, 5:01:18 PM

有新成员加入群聊时触发。

## 事件

| 字段 | 值 |
| --- | --- |
| 事件名 | GROUP\_MEMBER\_ADD |
| Intent | GROUP\_MEMBER\_EVENT (1<<24) |

### 事件体

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| timestamp | integer | 事件时间戳（Unix 秒） |
| group\_openid | string | 群 OpenID |
| member\_openid | string | 新加入成员的 OpenID |
| union\_group\_openid | string | 跨应用关联群openid，当绑定了3方应用时有效 |

### 事件示例

**示例1**
