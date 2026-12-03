---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/event/guild_create.html
title: 频道创建
last_updated: 7/21/2026, 3:25:45 AM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 频道创建

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/event/guild_create.html
> 官方“上次更新”：7/21/2026, 3:25:45 AM

机器人被加入到某个频道时触发。

## 事件

| 字段 | 值 |
| --- | --- |
| 事件名 | GUILD\_CREATE |
| Intent | GUILDS (1<<0) |

### 事件体

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 频道 ID |
| name | string | 频道名称 |
| icon | string | 频道头像 URL |
| owner\_id | string | 频道创建者 ID |
| member\_count | integer | 频道成员数 |
| max\_members | integer | 频道成员上限 |
| description | string | 频道简介 |
| joined\_at | string | 加入时间，ISO8601 格式 |
| op\_user\_id | string | 操作人 ID |

### 事件示例

**示例1**
