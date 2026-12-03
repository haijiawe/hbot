---
source: https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/role-group/delete_guild_member_role.html
title: 删除频道身份组成员
last_updated: 11/22/2023, 4:19:57 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 删除频道身份组成员

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/role-group/delete_guild_member_role.html
> 官方“上次更新”：11/22/2023, 4:19:57 PM

## 接口

## 功能描述

用于将 用户 `user_id` 从 频道 `guild_id` 的 `role_id` 身份组中移除。

-   需要使用的 `token` 对应的用户具备删除身份组成员权限。如果是机器人，要求被添加为管理员。
-   如果要删除的身份组 `ID` 是`5-子频道管理员`，需要增加 channel 对象来指定具体是哪个子频道。

## Content-Type

## 参数

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| channel | [Channel](/wiki/develop/api-v2/server-inter/channel/manage/channel/model.html#Channel) 对象 | 接收一个只填充了子频道 id 字段的对象 |

## 返回

成功返回 HTTP 状态码 `204`。

## 错误码

详见[错误码](/wiki/develop/api-v2/openapi/error/error.html)。

## 示例

请求数据包
