---
source: https://bot.q.qq.com/wiki/develop/pythonsdk/model/member.html
title: 成员对象(Member)
last_updated: 2/23/2022, 4:09:37 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 成员对象(Member)

> 来源：https://bot.q.qq.com/wiki/develop/pythonsdk/model/member.html
> 官方“上次更新”：2/23/2022, 4:09:37 PM

## Member

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| user | [User](user) | 用户的频道基础信息，只有成员相关接口中会填充此信息 |
| nick | string | 用户在频道内的昵称 |
| roles | string\[\] | 用户在频道内的身份组 ID，默认值可参考[DefaultRoleIDs](/wiki/develop/pythonsdk/model/role.html#DefaultRoleIDs) |
| joined\_at | string | 用户加入频道的时间，是个 `ISO8601 timestamp` 字符串，例："2021-11-23T15:16:48+08:00" |

### MemberWithGuildID

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| guild\_id | string | 频道 ID |
| user | [User](user) | 用户基础信息 |
| nick | string | 用户在频道内的昵称 |
| roles | string\[\] | 用户在频道内的身份 |
| joined\_at | string | 用户加入频道的时间，是个 `ISO8601 timestamp` 字符串，例："2021-11-23T15:16:48+08:00" |
