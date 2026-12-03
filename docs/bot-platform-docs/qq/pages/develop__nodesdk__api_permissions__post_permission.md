---
source: https://bot.q.qq.com/wiki/develop/nodesdk/api_permissions/post_permission.html
title: 创建频道 API 权限授权链接 v2.8.0
last_updated: 4/28/2022, 8:32:32 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 创建频道 API 权限授权链接 v2.8.0

> 来源：https://bot.q.qq.com/wiki/develop/nodesdk/api_permissions/post_permission.html
> 官方“上次更新”：4/28/2022, 8:32:32 PM

用于创建 API 接口权限授权链接，该链接指向 `guildID` 对应的频道 。调用成功后，参数指定的子频道会受到一条“申请授权【xxx】权限”消息，管理员点击可进行机器人 API 权限授予。

注意

-   需要建立 ws 连接。
-   每天只能在一个频道内发 `3` 条（默认值）频道权限授权链接，如需调整，请联系平台申请权限。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| guildID | 是 | string | [频道 ID](/wiki/develop/nodesdk/model/guild.html) |
| permissionDemandObj | 是 | [PermissionDemandToCreate](#permissiondemandtocreate) | 授权链接对象 |

### PermissionDemandToCreate

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| channel\_id | 是 | string | 授权链接发送的[子频道 ID](/wiki/develop/nodesdk/model/channel.html) |
| api\_identify | 是 | [APIPermissionDemandIdentify](#apipermissiondemandidentify) | API 权限需求标识对象 |
| desc | 否 | string | 机器人申请对应的 API 接口权限后可以使用功能的描述 |

### APIPermissionDemandIdentify

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| path | string | API 接口名，例如 `/guilds/{guild_id}/members/{user_id}` |
| method | string | 请求方法，例如 `GET` |

## 返回说明

返回 [APIPermissionDemand](#apipermissiondemand)对象。

### APIPermissionDemand

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| guild\_id | string | 申请接口权限的频道 ID |
| channel\_id | string | 接口权限需求授权链接发送的子频道 ID |
| api\_identify | [APIPermissionDemandIdentify](#apipermissiondemandidentify) | 权限接口唯一标识 |
| title | string | 接口权限链接中的接口权限描述信息 |
| desc | string | 接口权限链接中的机器人可使用功能的描述信息 |

## 返回示例

`data`：

此时打开“**channel\_id**”对应的频道，可看到一条机器人发出的 API 授权申请消息。
