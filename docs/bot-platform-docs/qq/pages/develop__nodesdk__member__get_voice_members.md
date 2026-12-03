---
source: https://bot.q.qq.com/wiki/develop/nodesdk/member/get_voice_members.html
title: 获取语音子频道在线成员列表 v2.9.5
last_updated: 6/2/2022, 2:45:56 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取语音子频道在线成员列表 v2.9.5

> 来源：https://bot.q.qq.com/wiki/develop/nodesdk/member/get_voice_members.html
> 官方“上次更新”：6/2/2022, 2:45:56 PM

用于获取 channelID 指定的语音子频道中，所有在线成员的详情列表。

注意

-   公域机器人暂不支持申请，仅私域机器人可用，选择私域机器人后默认开通。
-   注意: 开通后需要先将机器人从频道移除，然后重新添加，方可生效。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| channelID | 是 | string | 语音子频道 ID |

## 返回说明

返回 [Member](#member) 对象。

## Member

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| user | [User](#user) | 用户的频道基础信息，只有成员相关接口中会填充此信息 |
| nick | string | 用户在频道内的昵称 |
| roles | string\[\] | 用户在频道内的身份组 ID，默认值可参考[DefaultRoleIDs](/wiki/develop/nodesdk/guild/role_model.html#DefaultRoleIDs) |
| joined\_at | string | 用户加入频道的时间，是个 `ISO8601 timestamp` 字符串，例："2021-11-23T15:16:48+08:00" |

查询的子频道不是语音子频道，返回的status code为400

## User

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 用户 ID |
| username | string | 用户名 |
| avatar | string | 用户头像地址 |
| bot | boolean | 是否是机器人 |

## 返回示例

`data`：
