---
source: https://bot.q.qq.com/wiki/develop/pythonsdk/api/mute/mute_member.html
title: 禁言指定成员
last_updated: 6/24/2022, 6:27:11 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 禁言指定成员

> 来源：https://bot.q.qq.com/wiki/develop/pythonsdk/api/mute/mute_member.html
> 官方“上次更新”：6/24/2022, 6:27:11 PM

将频道指定成员（非管理员）禁言。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| guild\_id | 是 | string | [频道 ID](/wiki/develop/pythonsdk/model/guild.html) |
| user\_id | 是 | string | [成员 ID](/wiki/develop/pythonsdk/model/user.html) |
| mute\_end\_timestamp | string | 禁言到期时间戳，`绝对时间戳`，单位：`秒`（与 `seconds` 字段同时赋值的话，以该字段为准） |  |
| mute\_seconds | string | 禁言多少秒（两个字段二选一，**默认以 `mute_end_timstamp` 为准**） |  |

## 返回说明

成功返回空对象。

## 返回示例

`data`：
