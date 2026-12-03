---
source: https://bot.q.qq.com/wiki/develop/pythonsdk/api/pins_message/put_pins_message.html
title: 创建精华消息
last_updated: 6/24/2022, 6:27:11 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 创建精华消息

> 来源：https://bot.q.qq.com/wiki/develop/pythonsdk/api/pins_message/put_pins_message.html
> 官方“上次更新”：6/24/2022, 6:27:11 PM

用于将`messageId`添加为子频道 `channelId` 内的精华消息。

注意

-   精华消息在一个子频道内最多只能创建 `20` 条。
-   只有可见的消息才能被设置为精华消息。
-   接口返回对象中 `message_ids` 为当前请求后子频道内所有精华消息 `message_id` 数组。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| channel\_id | 是 | string | 子频道 ID |
| message\_id | 是 | string | 消息 ID |

## 返回说明

返回 [PinsMessage](#pinsmessage) 对象。

### PinsMessage

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| guild\_id | string | 频道 ID |
| channel\_id | string | 子频道 ID |
| message\_ids | string 列表 | 消息 ID 列表 |

## 返回示例

`data`：
