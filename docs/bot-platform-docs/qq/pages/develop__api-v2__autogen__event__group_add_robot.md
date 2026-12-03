---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/event/group_add_robot.html
title: 机器人加入群聊
last_updated: 11/16/2026, 5:01:18 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 机器人加入群聊

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/event/group_add_robot.html
> 官方“上次更新”：11/16/2026, 5:01:18 PM

机器人被添加到群聊时触发。

## 事件

| 字段 | 值 |
| --- | --- |
| 事件名 | GROUP\_ADD\_ROBOT |
| Intent | GROUP\_AND\_C2C\_EVENT (1<<25) |

### 事件体

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| timestamp | integer | 加入时间戳（Unix 秒） |
| group\_openid | string | 群 OpenID |
| op\_member\_openid | string | 操作添加机器人进群的群成员 OpenID |
| union\_group\_openid | string | 跨应用关联群openid，当绑定了3方应用时有效 |

### 事件示例

**机器人加入群聊**
