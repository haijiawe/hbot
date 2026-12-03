---
source: https://bot.q.qq.com/wiki/develop/pythonsdk/api/api_permissions/get_permissions.html
title: 获取频道可用权限列表
last_updated: 6/24/2022, 6:27:11 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取频道可用权限列表

> 来源：https://bot.q.qq.com/wiki/develop/pythonsdk/api/api_permissions/get_permissions.html
> 官方“上次更新”：6/24/2022, 6:27:11 PM

用于获取机器人在指定频道内可以使用的权限列表。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| guild\_id | 是 | string | [频道 ID](/wiki/develop/pythonsdk/model/guild.html) |

## 返回说明

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| apis | [APIPermission\[\]](#APIPermission) | 机器人可用权限列表 |

### APIPermission

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| path | string | API 接口名，例如 `/guilds/{guild_id}/members/{user_id}` |
| method | string | 请求方法，例如 `GET` |
| desc | string | API 接口名称，例如 获取频道信 |
| auth\_status | number | 授权状态，auth\_stats 为 `1` 时已授权 |

## 返回示例

`data`：
