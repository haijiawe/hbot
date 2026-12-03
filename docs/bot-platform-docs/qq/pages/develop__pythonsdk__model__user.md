---
source: https://bot.q.qq.com/wiki/develop/pythonsdk/model/user.html
title: 用户对象(User)
last_updated: 12/23/2021, 3:19:13 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 用户对象(User)

> 来源：https://bot.q.qq.com/wiki/develop/pythonsdk/model/user.html
> 官方“上次更新”：12/23/2021, 3:19:13 PM

用户对象中所涉及的 ID 类数据，都仅在机器人场景流通，与真实的 ID 无关，请不要理解为真实的 ID。

## User

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 用户 ID |
| username | string | 用户名 |
| avatar | string | 用户头像地址 |
| bot | boolean | 是否是机器人 |
| union\_openid | string | 特殊关联应用的 openid，需要特殊申请并配置后才会返回。如需申请，请联系平台运营人员。 |
| union\_user\_account | string | 机器人关联的互联应用的用户信息，与 union\_openid 关联的应用是同一个。如需申请，请联系平台运营人员。 |
