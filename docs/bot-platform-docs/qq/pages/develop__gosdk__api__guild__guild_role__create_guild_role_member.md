---
source: https://bot.q.qq.com/wiki/develop/gosdk/api/guild/guild_role/create_guild_role_member.html
title: 添加频道身份组成员
last_updated: 4/29/2022, 2:13:18 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 添加频道身份组成员

> 来源：https://bot.q.qq.com/wiki/develop/gosdk/api/guild/guild_role/create_guild_role_member.html
> 官方“上次更新”：4/29/2022, 2:13:18 PM

添加频道身份组成员。

## 使用示例

注意

-   需要使用的 `token` 对应的用户具备增加身份组成员权限，如果是机器人，要求被添加为管理员。
-   如果要增加的身份组 `ID` 是子频道管理员，需要增加 `Channel` 对象来指定具体是哪个子频道。

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| guildId | 是 | string | 频道 ID |
| roleId | 是 | string | 身份组 ID |
| userId | 是 | string | 用户 ID |
| MemberAddRoleBody | 是 | [MemberAddRoleBody](#MemberAddRoleBody) | 请求体参数，目前只需要填入一个子频道 ID |

### MemberAddRoleBody

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| Channel | [Channel](#channel) | 子频道对象 |

### Channel

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 子频道 ID |
