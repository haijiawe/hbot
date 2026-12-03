---
source: https://bot.q.qq.com/wiki/develop/pythonsdk/api/message/post_reference_messages.html
title: 发送引用消息
last_updated: 6/24/2022, 6:27:11 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 发送引用消息

> 来源：https://bot.q.qq.com/wiki/develop/pythonsdk/api/message/post_reference_messages.html
> 官方“上次更新”：6/24/2022, 6:27:11 PM

注意

-   只支持引用机器人自己发送到的消息以及用户@机器人产生的消息。
-   发送成功之后，会触发一个创建消息的事件。

## 使用示例

使用方式同[发送消息](/wiki/develop/pythonsdk/api/message/post_message.html)，在[MessageSendRequest](/wiki/develop/pythonsdk/model/message.html#messagesendrequest)中设置[MessageReference](/wiki/develop/pythonsdk/model/message.html#messagereference)即可发送引用消息。

## 参数说明

| 参数 | 必填 | 类型 | 说明 |
| --- | --- | --- | --- |
| channel\_id | 是 | string | 子频道 ID |
| content | 是 | string | 消息内容 |
| msg\_id | 是 | string | 消息ID |
| message\_reference | 是 | [Reference](#reference) | 引用消息体 |

引用消息支持内嵌格式、消息模板及图片，设置相应参数即可。

# Reference

| 参数 | 必填 | 类型 | 说明 |
| --- | --- | --- | --- |
| message\_id | 是 | string | 需要引用回复的消息 ID |
| ignore\_get\_message\_error | 是 | bool | 是否忽略获取引用消息详情错误，默认否 |

## 返回说明

返回[Message](#message) 对象。

### Message

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 消息 ID |
| channel\_id | string | 子频道 ID |
| guild\_id | string | 频道 ID |
| content | string | 消息内容 |
| timestamp | string | 消息创建时间，是个 `iISO8601 timestamp` 字符串，例："2021-11-23T15:16:48+08:00" |
| author | [User](/wiki/develop/pythonsdk/model/user.html) | 消息创建者 |
| member | [Member](/wiki/develop/pythonsdk/model/member.html) | 消息创建者的 member 信息 |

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
