---
source: https://bot.q.qq.com/wiki/develop/pythonsdk/api/guild/guild_role/get_guild_roles.html
title: 获取频道身份组列表
last_updated: 6/24/2022, 6:27:11 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取频道身份组列表

> 来源：https://bot.q.qq.com/wiki/develop/pythonsdk/api/guild/guild_role/get_guild_roles.html
> 官方“上次更新”：6/24/2022, 6:27:11 PM

获取频道身份组列表。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| guild\_id | 是 | string | 频道 ID |

## 返回说明

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| guild\_id | string | 频道 ID |
| roles | [GuildRole\[\]](#guildrole) | 频道身份组对象数组 |

### GuildRole

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 身份组 ID |
| name | string | 名称 |
| color | number | ARGB 的 HEX 十六进制颜色值转换后的十进制数值（例：4294927682） |
| hoist | number | 是否在成员列表中单独展示: 0-否, 1-是 |
| number | number | 人数 |
| member\_limit | number | 成员上限 |

## 返回示例

`data`：
