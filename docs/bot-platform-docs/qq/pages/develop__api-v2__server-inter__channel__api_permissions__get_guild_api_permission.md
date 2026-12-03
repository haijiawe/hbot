---
source: https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/api_permissions/get_guild_api_permission.html
title: 获取机器人在频道可用权限列表
last_updated: 11/22/2023, 4:19:57 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取机器人在频道可用权限列表

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/api_permissions/get_guild_api_permission.html
> 官方“上次更新”：11/22/2023, 4:19:57 PM

## 接口

## 功能描述

用于获取机器人在频道 `guild_id` 内可以使用的权限列表。

## Content-Type

## 返回

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| apis | [APIPermission](/wiki/develop/api-v2/server-inter/channel/api_permissions/model.html#APIPermission) 对象数组 | 机器人可用权限列表 |

## 错误码

详见[错误码](/wiki/develop/api-v2/openapi/error/error.html)。

## 示例

响应数据包
