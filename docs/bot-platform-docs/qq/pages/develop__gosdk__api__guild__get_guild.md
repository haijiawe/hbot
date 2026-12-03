---
source: https://bot.q.qq.com/wiki/develop/gosdk/api/guild/get_guild.html
title: 获取频道详情
last_updated: 4/29/2022, 2:13:18 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取频道详情

> 来源：https://bot.q.qq.com/wiki/develop/gosdk/api/guild/get_guild.html
> 官方“上次更新”：4/29/2022, 2:13:18 PM

获取频道详情信息。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| guildId | 是 | string | 频道 ID |

## 返回说明

返回 [Guild](#guild) 对象。

### Guild

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| ID | string | 频道 ID |
| Name | string | 频道名称 |
| Icon | string | 频道头像 |
| OwnerID | string | 拥有者ID |
| IsOwner | bool | 当前人是否是创建人 |
| MemberCount | int | 成员数 |
| MaxMembers | int64 | 最大成员数 |
| Desc | string | 描述 |
| JoinedAt | Timestamp | 当前用户加入群的时间，此字段只在GUILD\_CREATE事件中使用 |

## 返回示例

`data`：
