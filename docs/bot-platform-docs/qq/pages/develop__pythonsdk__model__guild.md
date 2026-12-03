---
source: https://bot.q.qq.com/wiki/develop/pythonsdk/model/guild.html
title: 频道对象(Guild)
last_updated: 12/23/2021, 3:19:13 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 频道对象(Guild)

> 来源：https://bot.q.qq.com/wiki/develop/pythonsdk/model/guild.html
> 官方“上次更新”：12/23/2021, 3:19:13 PM

频道对象中所涉及的 ID 类数据，都仅在机器人场景流通，与真实的 ID 无关，请不要理解为真实的 ID。

### Guild

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 频道ID |
| name | string | 频道名称 |
| icon | string | 频道头像地址 |
| owner\_id | string | 创建人用户ID |
| owner | boolean | 当前人是否是创建人 |
| member\_count | number | 成员数 |
| max\_members | number | 最大成员数 |
| description | string | 描述 |
| joined\_at | string | 加入时间 |
