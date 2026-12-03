---
source: https://bot.q.qq.com/wiki/develop/nodesdk/guild/patch_guild_role.html
title: 修改频道身份组 v1.0.0
last_updated: 1/1/2022, 12:28:26 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 修改频道身份组 v1.0.0

> 来源：https://bot.q.qq.com/wiki/develop/nodesdk/guild/patch_guild_role.html
> 官方“上次更新”：1/1/2022, 12:28:26 PM

修改频道身份组信息。

## 使用示例

注意

需要使用的 token 对应的用户具备创建身份组权限。如果是机器人，要求被添加为管理员。

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| guildId | 是 | string | 频道 ID |
| roleId | 是 | string | 身份组 ID |
| roleInfo | 是 | [RoleInfo](#roleinfo) | 频道身份组参数 |

### RoleInfo

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| name | 是 | string | 名称 |
| color | 否 | number | ARGB 的 HEX 十六进制颜色值转换后的十进制数值（例：4294927682） |
| hoist | 否 | number | 在成员列表中单独展示: 0-否, 1-是 |

## 返回说明

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| guild\_id | string | 频道 ID |
| role\_id | string | 身份组 ID |
| role | [GuildRole](#guildrole) | 频道身份组对象 |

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

`data`:
