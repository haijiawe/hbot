---
source: https://bot.q.qq.com/wiki/develop/nodesdk/dms/post_dms_messages.html
title: 发送私信消息 v2.6.0
last_updated: 1/20/2022, 10:44:29 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 发送私信消息 v2.6.0

> 来源：https://bot.q.qq.com/wiki/develop/nodesdk/dms/post_dms_messages.html
> 官方“上次更新”：1/20/2022, 10:44:29 PM

用于发送私信消息，前提是已经创建了私信会话。

## 功能描述

-   私信的 `guild_id` 在[创建私信会话](/wiki/develop/nodesdk/dms/post_dms.html)时以及[私信消息事件](/wiki/develop/api/gateway/direct_message.html)中获取。
-   私信场景下，每个机器人每天可以对一个用户发 `2` 条主动消息。
-   私信场景下，每个机器人每天累计可以发 `200` 条主动消息。
-   私信场景下，被动消息没有条数限制。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| guildId | 是 | string | [私信频道 ID](/wiki/develop/nodesdk/model/dms.html) |
| msgObj | 是 | [MessageToCreate](/wiki/develop/nodesdk/message/post_messages.html#messagetocreate) | 消息体 ，参考[发送消息](/wiki/develop/nodesdk/message/post_messages.html) |

## 返回说明

同[发送消息返回说明](/wiki/develop/nodesdk/message/post_messages.html#返回说明)，返回[Message](/wiki/develop/nodesdk/message/post_messages.html#message) 对象。

## 返回示例

参考[发送消息返回示例](/wiki/develop/nodesdk/message/post_messages.html#返回示例)。
