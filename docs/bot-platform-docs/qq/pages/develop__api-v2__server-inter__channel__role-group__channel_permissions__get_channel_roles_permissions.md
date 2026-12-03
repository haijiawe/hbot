---
source: https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/role-group/channel_permissions/get_channel_roles_permissions.html
title: 获取子频道身份组权限
last_updated: 11/22/2023, 4:19:57 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取子频道身份组权限

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/role-group/channel_permissions/get_channel_roles_permissions.html
> 官方“上次更新”：11/22/2023, 4:19:57 PM

## 接口

## 功能描述

用于获取子频道 `channel_id` 下身份组 `role_id` 的权限。

-   要求操作人具有管理子频道的权限，如果是机器人，则需要将机器人设置为管理员。

## Content-Type

## 返回

返回 [ChannelPermissions](/wiki/develop/api-v2/server-inter/channel/role-group/channel_permissions/model.html#channelpermissions) 对象。

## 错误码

详见[错误码](/wiki/develop/api-v2/openapi/error/error.html)。

## 示例

请求数据包

响应数据包
