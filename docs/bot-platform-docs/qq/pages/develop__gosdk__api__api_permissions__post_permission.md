---
source: https://bot.q.qq.com/wiki/develop/gosdk/api/api_permissions/post_permission.html
title: 创建频道 API 权限授权链接
last_updated: 4/29/2022, 2:13:18 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 创建频道 API 权限授权链接

> 来源：https://bot.q.qq.com/wiki/develop/gosdk/api/api_permissions/post_permission.html
> 官方“上次更新”：4/29/2022, 2:13:18 PM

用于创建 API 接口权限授权链接，该链接指向 `guildID` 对应的频道 。调用成功后，参数指定的子频道会受到一条”申请授权【xxx】权限“消息，管理员点击可进行机器人 API 权限授予。

注意

-   需要建立 ws 连接。
-   每天只能在一个频道内发 `3` 条（默认值）频道权限授权链接，如需调整，请联系平台申请权限。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| guildId | 是 | string | [频道 ID](/wiki/develop/gosdk/model/guild.html) |
| demand | 是 | [APIPermissionDemandToCreate](#APIPermissionDemandToCreate) | 授权链接对象 |

### APIPermissionDemandToCreate

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| ChannelID | 是 | string | 授权链接发送的[子频道 ID](/wiki/develop/gosdk/model/channel.html) |
| APIIdentify | 是 | [APIPermissionDemandIdentify](#APIPermissionDemandIdentify) | API 权限需求标识对象 |
| Desc | 否 | string | 机器人申请对应的 API 接口权限后可以使用功能的描述 |

### APIPermissionDemandIdentify

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| Path | string | API 接口名，例如 `/guilds/{guild_id}/members/{user_id}` |
| Method | string | 请求方法，例如 `GET` |

## 返回说明

返回 [APIPermissionDemand](#APIPermissionDemand)对象。

### APIPermissionDemand

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| GuildID | string | 申请接口权限的频道 ID |
| ChannelID | string | 接口权限需求授权链接发送的子频道 ID |
| APIIdentify | [APIPermissionDemandIdentify](#APIPermissionDemandIdentify) | 权限接口唯一标识 |
| Title | string | 接口权限链接中的接口权限描述信息 |
| Desc | string | 接口权限链接中的机器人可使用功能的描述信息 |

## 返回示例

`data`：

此时打开”**ChannelID**“对应的频道，可看到一条机器人发出的 API 授权申请消息。
