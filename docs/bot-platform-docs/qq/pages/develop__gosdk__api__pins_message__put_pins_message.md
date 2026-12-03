---
source: https://bot.q.qq.com/wiki/develop/gosdk/api/pins_message/put_pins_message.html
title: 创建精华消息
last_updated: 4/29/2022, 2:13:18 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 创建精华消息

> 来源：https://bot.q.qq.com/wiki/develop/gosdk/api/pins_message/put_pins_message.html
> 官方“上次更新”：4/29/2022, 2:13:18 PM

用于将`messageId`添加为子频道 `channelId` 内的精华消息。

注意

-   精华消息在一个子频道内最多只能创建 `20` 条。
-   只有可见的消息才能被设置为精华消息。
-   接口返回对象中 `message_ids` 为当前请求后子频道内所有精华消息 `message_id` 数组。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| channelId | 是 | string | 子频道 ID |
| msgId | 是 | string | 消息 ID |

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
