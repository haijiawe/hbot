---
source: https://bot.q.qq.com/wiki/develop/gosdk/model/member.html
title: 成员对象(Member)
last_updated: 4/29/2022, 2:13:18 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 成员对象(Member)

> 来源：https://bot.q.qq.com/wiki/develop/gosdk/model/member.html
> 官方“上次更新”：4/29/2022, 2:13:18 PM

## Member

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| GuildID | string | 频道ID |
| User | [User](user) | 用户基础信息，来自 QQ 资料，只有成员相关接口中会填充此信息 |
| Nick | string | 用户在频道内的昵称 |
| Roles | string\[\] | 用户在频道内的身份组 ID，默认值可参考[DefaultRoleIDs](/wiki/develop/gosdk/guild/role_model.html#DefaultRoleIDs) |
| JoinedAt | [Timestamp](#Timestamp) | 用户加入频道的时间，是个 `ISO8601 timestamp` 字符串，例："2021-11-23T15:16:48+08:00" |

## Timestamp

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| Timestamp | string | 时间 |
