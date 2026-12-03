---
source: https://bot.q.qq.com/wiki/develop/gosdk/api/direct_msg/post_direct_message.html
title: 发送私信消息
last_updated: 4/29/2022, 2:13:18 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 发送私信消息

> 来源：https://bot.q.qq.com/wiki/develop/gosdk/api/direct_msg/post_direct_message.html
> 官方“上次更新”：4/29/2022, 2:13:18 PM

用于发送私信消息，前提是已经创建了私信会话。

## 功能描述

-   私信的 guild\_id 在[创建私信会话](/wiki/develop/gosdk/api/direct_msg/create_direct_message.html)时以及[私信消息事件](/wiki/develop/gosdk/websocket/listen_events.html)中获取
-   私信场景下，每个机器人每天可以对一个用户发 2 条主动消息。
-   私信场景下，每个机器人每天累计可以发 200 条主动消息。
-   私信场景下，被动消息没有条数限制。

## 使用示例

## 参数说明

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| directMsg | DirectMessage | 创建的私信会话频道[guild\_id](/wiki/develop/gosdk/api/direct_msg/create_direct_message.html#返回说明) |
| MessageToCreate | [MessageToCreate](../message/post_message#MessageToCreate) | 消息体 |

## 返回说明

返回[Message](/wiki/develop/gosdk/api/message/post_message.html#message) 对象

## 返回示例

同[发送消息返回示例](/wiki/develop/gosdk/api/message/post_message.html#返回示例)
