---
source: https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/role-group/channel_permissions/put_channel_roles_permissions.html
title: 修改子频道身份组权限
last_updated: 11/22/2023, 4:19:57 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 修改子频道身份组权限

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/role-group/channel_permissions/put_channel_roles_permissions.html
> 官方“上次更新”：11/22/2023, 4:19:57 PM

## 接口

## 功能描述

用于修改子频道 channel\_id 下身份组 role\_id 的权限。

-   要求操作人具有`管理子频道`的权限，如果是机器人，则需要将机器人设置为管理员。
-   参数包括`add`和`remove`两个字段，分别表示授予的权限以及删除的权限。要授予身份组权限即把`add`对应位置 1，删除身份组权限即把`remove`对应位置 1。当两个字段同一位都为 1，表现为删除权限。
-   本接口不支持修改`可管理子频道`权限。

## Content-Type

## 参数

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| [add](/wiki/develop/api-v2/server-inter/channel/role-group/channel_permissions/model.html#permission) | string | 字符串形式的位图表示赋予用户的权限 |
| [remove](/wiki/develop/api-v2/server-inter/channel/role-group/channel_permissions/model.html#permission) | string | 字符串形式的位图表示删除用户的权限 |

## 返回

成功返回 HTTP 状态码 `204`。

## 错误码

详见[错误码](/wiki/develop/api-v2/openapi/error/error.html)。

## 示例

请求数据包
