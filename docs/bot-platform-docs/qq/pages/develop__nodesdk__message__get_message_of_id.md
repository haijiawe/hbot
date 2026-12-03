---
source: https://bot.q.qq.com/wiki/develop/nodesdk/message/get_message_of_id.html
title: 获取指定消息 v1.0.0
last_updated: 1/1/2022, 12:28:26 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取指定消息 v1.0.0

> 来源：https://bot.q.qq.com/wiki/develop/nodesdk/message/get_message_of_id.html
> 官方“上次更新”：1/1/2022, 12:28:26 PM

获取指定消息。

## 使用示例

## 参数说明

| 参数 | 必填 | 类型 | 说明 |
| --- | --- | --- | --- |
| channelID | 是 | string | 子频道 ID |
| messageID | 是 | string | 消息 ID |

## 返回说明

| 参数 | 类型 | 说明 |
| --- | --- | --- |
| message | [Message](#message) | 返回 message 对象 |

### Message

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 消息 ID |
| channel\_id | string | 子频道 ID |
| guild\_id | string | 频道 ID |
| content | string | 消息内容 |
| timestamp | string | 消息创建时间，是个 `iISO8601 timestamp` 字符串，例："2021-11-23T15:16:48+08:00" |
| author | [User](#user) | 消息创建者 |
| member | [Member](#member) | 消息创建者的 member 信息 |

### User

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 用户 ID |
| username | string | 用户名 |
| bot | boolean | 是否是机器人 |

### Member

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| roles | string\[\] | 用户在频道内的身份组 ID，默认值可参考[DefaultRoleIDs](#defaultroleids) |
| joined\_at | string | 用户加入频道的时间，是个 `ISO8601 timestamp` 字符串，例："2021-11-23T15:16:48+08:00" |

### DefaultRoleIDs

系统默认生成下列身份组 ID。

| 身份组 ID 默认值 | 描述 |
| --- | --- |
| 1 | 全体成员 |
| 2 | 管理员 |
| 4 | 群主/创建者 |
| 5 | 子频道管理员 |

## 返回示例

`data`:
