---
source: https://bot.q.qq.com/wiki/develop/gosdk/api/direct_msg/create_direct_message.html
title: 创建私信会话
last_updated: 4/29/2022, 2:13:18 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 创建私信会话

> 来源：https://bot.q.qq.com/wiki/develop/gosdk/api/direct_msg/create_direct_message.html
> 官方“上次更新”：4/29/2022, 2:13:18 PM

用于机器人和在同一个频道内的成员创建私信会话。

注意

机器人和用户存在共同频道才能创建私信会话

## 使用示例

## 参数说明

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| request | [CreateDirectMessage](#CreateDirectMessage) | 私信频道创建请求 |

## CreateDirectMessage

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| SourceGuildID | string | 源频道 ID |
| RecipientID | string | 接收者 ID |

## 返回说明

成功创建后，返回[DirectMessage](#DirectMessage)对象返回创建成功的频道 ID，子频道 ID 和创建时间。

## DirectMessage

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| GuildID | string | 频道 ID |
| ChannelID | string | 子频道 ID |
| CreateTime | string | 创建时间 |

## 返回示例

`data`：
