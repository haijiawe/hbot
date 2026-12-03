---
source: https://bot.q.qq.com/wiki/develop/nodesdk/member/get_member.html
title: 获取频道成员详情 v1.0.0
last_updated: 1/11/2022, 7:40:35 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取频道成员详情 v1.0.0

> 来源：https://bot.q.qq.com/wiki/develop/nodesdk/member/get_member.html
> 官方“上次更新”：1/11/2022, 7:40:35 PM

获取频道下某个成员的信息。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| guildId | 是 | string | 频道 ID |
| userId | 是 | string | 用户 ID |

## 返回说明

返回 [Member](#member) 对象。

### Member

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| user | [User](#user) | 用户的频道基础信息，只有成员相关接口中会填充此信息 |
| nick | string | 用户在频道内的昵称 |
| roles | string\[\] | 用户在频道内的身份组 ID，默认值可参考[DefaultRoleIDs](#defaultroleids) |
| joined\_at | string | 用户加入频道的时间，是个 `ISO8601 timestamp` 字符串，例："2021-11-23T15:16:48+08:00" |

### User

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 用户 ID |
| username | string | 用户名 |
| avatar | string | 用户头像地址 |
| bot | boolean | 是否是机器人 |

### DefaultRoleIDs

系统默认生成下列身份组 ID:

| 身份组 ID 默认值 | 描述 |
| --- | --- |
| 1 | 全体成员 |
| 2 | 管理员 |
| 4 | 群主/创建者 |
| 5 | 子频道管理员 |

## 返回示例

`data`：
