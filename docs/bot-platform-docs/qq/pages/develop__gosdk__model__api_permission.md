---
source: https://bot.q.qq.com/wiki/develop/gosdk/model/api_permission.html
title: API 权限对象
last_updated: 4/29/2022, 2:13:18 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# API 权限对象

> 来源：https://bot.q.qq.com/wiki/develop/gosdk/model/api_permission.html
> 官方“上次更新”：4/29/2022, 2:13:18 PM

## 接口权限对象(APIPermission)

### APIPermission

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| Path | string | API 接口名，例如 `/guilds/{guild_id}/members/{user_id}` |
| Method | string | 请求方法，例如 `GET` |
| Desc | string | API 接口名称，例如 获取频道信 |
| AuthStatus | int | 授权状态，AuthStatus 为 `1` 时已授权 |

## 接口权限需求对象（APIPermissionDemand）

### APIPermissionDemand

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| GuildID | string | 申请接口权限的频道 ID |
| ChannelID | string | 接口权限需求授权链接发送的子频道 ID |
| APIIdentify | [APIPermissionDemandIdentify](#APIPermissionDemandIdentify) | 权限接口唯一标识 |
| Title | string | 接口权限链接中的接口权限描述信息 |
| Desc | string | 接口权限链接中的机器人可使用功能的描述信息 |

## 接口权限需求标识对象（APIPermissionDemandIdentify）

### APIPermissionDemandIdentify

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| Path | string | API 接口名，例如 `/guilds/{guild_id}/members/{user_id}` |
| Method | string | 请求方法，例如 `GET` |
