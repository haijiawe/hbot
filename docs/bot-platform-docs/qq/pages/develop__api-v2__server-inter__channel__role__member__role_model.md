---
source: https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/role/member/role_model.html
title: 频道身份组对象(Role)
last_updated: 11/22/2023, 4:19:57 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 频道身份组对象(Role)

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/role/member/role_model.html
> 官方“上次更新”：11/22/2023, 4:19:57 PM

## Role

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 身份组ID |
| name | string | 名称 |
| color | uint32 | ARGB的HEX十六进制颜色值转换后的十进制数值 |
| hoist | uint32 | 是否在成员列表中单独展示: 0-否, 1-是 |
| number | uint32 | 人数 |
| member\_limit | uint32 | 成员上限 |

## DefaultRoleIDs(系统默认生成下列身份组ID)

| 身份组ID默认值 | 描述 |
| --- | --- |
| 1 | 全体成员 |
| 2 | 管理员 |
| 4 | 群主/创建者 |
| 5 | 子频道管理员 |
