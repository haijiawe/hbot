---
source: https://bot.q.qq.com/wiki/develop/nodesdk/guild/delete_guild_role.html
title: 删除频道身份组 v1.0.0
last_updated: 1/1/2022, 12:28:26 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 删除频道身份组 v1.0.0

> 来源：https://bot.q.qq.com/wiki/develop/nodesdk/guild/delete_guild_role.html
> 官方“上次更新”：1/1/2022, 12:28:26 PM

删除频道身份组。

## 使用示例

注意

-   需要使用的 `token` 对应的用户具备增加身份组成员权限。如果是机器人，要求被添加为管理员。
-   如果要删除的身份组 ID 是[5-子频道管理员](#defaultroleids)，需要增加 channel 对象来指定具体是哪个子频道

### DefaultRoleIDs

系统默认生成下列身份组 ID:

| 身份组 ID 默认值 | 描述 |
| --- | --- |
| 1 | 全体成员 |
| 2 | 管理员 |
| 4 | 群主/创建者 |
| 5 | 子频道管理员 |

## 参数说明

| 参数 | 必填 | 类型 | 说明 |
| --- | --- | --- | --- |
| guildId | 是 | string | 频道 ID |
| roleId | 是 | string | 身份组 ID |

## 返回说明

返回结果为空。

## 返回示例

`data`：
