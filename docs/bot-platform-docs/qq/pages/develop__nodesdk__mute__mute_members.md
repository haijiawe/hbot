---
source: https://bot.q.qq.com/wiki/develop/nodesdk/mute/mute_members.html
title: 禁言批量成员 v2.9.2
last_updated: 5/12/2022, 10:26:03 AM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 禁言批量成员 v2.9.2

> 来源：https://bot.q.qq.com/wiki/develop/nodesdk/mute/mute_members.html
> 官方“上次更新”：5/12/2022, 10:26:03 AM

将频道批量成员（非管理员）禁言。

该接口同样可用于解除批量禁言，具体使用见[解除批量成员禁言](#%E8%A7%A3%E9%99%A4%E6%89%B9%E9%87%8F%E7%A6%81%E8%A8%80)。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| guildID | 是 | string | [频道 ID](/wiki/develop/nodesdk/model/guild.html) |
| userIDList | 是 | Array | [成员 ID](/wiki/develop/nodesdk/model/user.html) |
| options | 是 | [MuteOptions](#muteoptions) | 禁言时长控制参数 |

### MuteOptions

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| timeTo | string | 禁言到期时间戳，`绝对时间戳`，单位：`秒`（与 `seconds` 字段同时赋值的话，以该字段为准） |
| seconds | string | 禁言多少秒（两个字段二选一，**默认以 `timeTo` 为准**） |

#### 解除批量禁言

该接口同样支持**解除批量成员禁言**，将`timeTo`或`seconds`传值为字符串`'0'`即可。

## 返回说明

成功返回空对象。

## 返回示例

`data`：
