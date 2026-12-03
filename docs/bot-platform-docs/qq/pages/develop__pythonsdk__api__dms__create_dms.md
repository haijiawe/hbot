---
source: https://bot.q.qq.com/wiki/develop/pythonsdk/api/dms/create_dms.html
title: 创建私信会话
last_updated: 6/24/2022, 6:27:11 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 创建私信会话

> 来源：https://bot.q.qq.com/wiki/develop/pythonsdk/api/dms/create_dms.html
> 官方“上次更新”：6/24/2022, 6:27:11 PM

用于机器人和在同一个频道内的成员创建私信会话。

注意

机器人和用户存在共同频道才能创建私信会话。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| guild\_id | 是 | string | [源频道 ID](/wiki/develop/pythonsdk/model/guild.html) |
| user\_id | 是 | string | [接收者 ID](/wiki/develop/pythonsdk/model/user.html) |

## 返回说明

返回[DMS](#dms)对象。

### DMS

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| guild\_id | string | 私信会话关联的频道 ID |
| channel\_id | string | 私信会话关联的子频道 ID |
| create\_time | string | 创建私信会话时间戳 |

## 返回示例
