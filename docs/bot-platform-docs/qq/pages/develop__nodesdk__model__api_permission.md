---
source: https://bot.q.qq.com/wiki/develop/nodesdk/model/api_permission.html
title: API 权限对象 v2.8.0
last_updated: 1/27/2022, 1:26:54 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# API 权限对象 v2.8.0

> 来源：https://bot.q.qq.com/wiki/develop/nodesdk/model/api_permission.html
> 官方“上次更新”：1/27/2022, 1:26:54 PM

## 接口权限对象(APIPermission)

### APIPermission

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| path | string | API 接口名，例如 `/guilds/{guild_id}/members/{user_id}` |
| method | string | 请求方法，例如 `GET` |
| desc | string | API 接口名称，例如 获取频道信 |
| auth\_status | number | 授权状态，`auth_stats` 为 `1` 时已授权 |

## 接口权限需求对象（APIPermissionDemand）

### APIPermissionDemand

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| guild\_id | string | 申请接口权限的频道 ID |
| channel\_id | string | 接口权限需求授权链接发送的子频道 ID |
| api\_identify | [APIPermissionDemandIdentify](#apipermissiondemandidentify) | 权限接口唯一标识 |
| title | string | 接口权限链接中的接口权限描述信息 |
| desc | string | 接口权限链接中的机器人可使用功能的描述信息 |

## 接口权限需求标识对象（APIPermissionDemandIdentify）

### APIPermissionDemandIdentify

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| path | string | API 接口名，例如 `/guilds/{guild_id}/members/{user_id}` |
| method | string | 请求方法，例如 `GET` |
