---
source: https://bot.q.qq.com/wiki/develop/gosdk/api/user/me_guilds.html
title: 获取当前用户频道列表
last_updated: 4/29/2022, 2:13:18 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取当前用户频道列表

> 来源：https://bot.q.qq.com/wiki/develop/gosdk/api/user/me_guilds.html
> 官方“上次更新”：4/29/2022, 2:13:18 PM

### 使用示例

### 参数说明

`GuildPager`表示获取频道列表范围

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| before | 否 | string | 读取此 guild id 之前的数据 |
| after | 否 | string | 读取此 guild id 之后的数据 |
| limit | 否 | number | 每次拉取多少条数据，最大不超过 100，默认 100 |

注意

before、after 同时存在时，以 before 为准。

### 返回说明

当前用户所加入的所有 [Guild](#Guild) 对象列表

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

### 返回示例

`data`：
