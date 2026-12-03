---
source: https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/role/member/delete_member.html
title: 删除频道成员
last_updated: 11/22/2023, 4:19:57 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 删除频道成员

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/role/member/delete_member.html
> 官方“上次更新”：11/22/2023, 4:19:57 PM

## 接口

## 功能描述

用于删除 `guild_id` 指定的频道下的成员 `user_id`。

-   需要使用的 `token` 对应的用户具备踢人权限。如果是机器人，要求被添加为管理员。
-   操作成功后，会触发**频道成员删除事件**。
-   无法移除身份为管理员的成员

注意

-   公域机器人暂不支持申请，仅私域机器人可用，选择私域机器人后默认开通。
-   注意: 开通后需要先将机器人从频道移除，然后重新添加，方可生效。

## Content-Type

## 参数

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| add\_blacklist | bool | 删除成员的同时，将该用户添加到频道黑名单中 |
| delete\_history\_msg\_days | int | 删除成员的同时，撤回该成员的消息，可以指定撤回消息的时间范围 |

注：消息撤回时间范围仅支持固定的天数：`3`，`7`，`15`，`30`。 特殊的时间范围：`-1: 撤回全部消息`。默认值为`0`不撤回任何消息。

## 返回

成功返回 HTTP 状态码 `204`。

## 错误码

详见[错误码](/wiki/develop/api-v2/openapi/error/error.html)。

## 示例

请求数据包
