---
source: https://bot.q.qq.com/wiki/develop/pythonsdk/api/mute/mute_multi_member.html
title: 批量禁言成员
last_updated: 6/24/2022, 6:27:11 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 批量禁言成员

> 来源：https://bot.q.qq.com/wiki/develop/pythonsdk/api/mute/mute_multi_member.html
> 官方“上次更新”：6/24/2022, 6:27:11 PM

用于将频道的指定批量成员（非管理员）禁言。要求机器人有管理员权限

该接口同样可用于批量解除禁言，具体使用见[批量解除禁言](#%E6%89%B9%E9%87%8F%E8%A7%A3%E9%99%A4%E7%A6%81%E8%A8%80)。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| guild\_id | 是 | string | [频道 ID](/wiki/develop/pythonsdk/model/guild.html) |
| user\_ids | string 列表 | 禁言成员的 user\_id 列表 |  |
| mute\_end\_timestamp | string | 禁言到期时间戳，`绝对时间戳`，单位：`秒`（与 `seconds` 字段同时赋值的话，以该字段为准） |  |
| mute\_seconds | string | 禁言多少秒（两个字段二选一，**默认以 `mute_end_timstamp` 为准**） |  |

#### 批量解除禁言

该接口同样支持**批量解除禁言**，将`mute_end_timestamp`或`mute_seconds`传值为字符串`'0'`即可，同时附上需要解除禁言的 user\_id 列表。

## 返回说明

返回设置成功的成员 user\_id 列表

## 返回示例

`data`：
