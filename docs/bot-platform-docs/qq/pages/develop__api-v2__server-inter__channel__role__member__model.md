---
source: https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/role/member/model.html
title: 成员对象(Member)
last_updated: 11/22/2023, 4:19:57 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 成员对象(Member)

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/role/member/model.html
> 官方“上次更新”：11/22/2023, 4:19:57 PM

## Member

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| user | [User](/wiki/develop/api-v2/server-inter/channel/manage/user/model.html#user) | 用户的频道基础信息，只有成员相关接口中会填充此信息 |
| nick | string | 用户的昵称 |
| roles | string 数组 | 用户在频道内的身份组ID, 默认值可参考[DefaultRoles](/wiki/develop/api-v2/server-inter/channel/role/member/role_model.html#DefaultRoles) |
| joined\_at | ISO8601 timestamp | 用户加入频道的时间 |

## MemberWithGuildID

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| guild\_id | string | 频道id |
| user | [User](/wiki/develop/api-v2/server-inter/channel/manage/user/model.html#user) | 用户的频道基础信息 |
| nick | string | 用户的昵称 |
| roles | string 数组 | 用户在频道内的身份 |
| joined\_at | ISO8601 timestamp | 用户加入频道的时间 |
