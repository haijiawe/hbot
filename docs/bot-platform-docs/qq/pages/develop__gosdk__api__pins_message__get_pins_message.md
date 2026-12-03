---
source: https://bot.q.qq.com/wiki/develop/gosdk/api/pins_message/get_pins_message.html
title: 获取精华消息
last_updated: 4/29/2022, 2:13:18 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取精华消息

> 来源：https://bot.q.qq.com/wiki/develop/gosdk/api/pins_message/get_pins_message.html
> 官方“上次更新”：4/29/2022, 2:13:18 PM

用于获取子频道 `channelId` 内的精华消息。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| channelId | 是 | string | 子频道 ID |

## 返回说明

返回 [PinsMessage](#PinsMessage) 对象。

### PinsMessage

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| GuildID | string | 频道 ID |
| ChannelID | string | 子频道 ID |
| MessageIDs | string\[\] | 消息 ID |

## 返回示例

`data`：
