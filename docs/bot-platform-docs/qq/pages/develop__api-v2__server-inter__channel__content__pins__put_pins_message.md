---
source: https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/content/pins/put_pins_message.html
title: 添加精华消息
last_updated: 11/22/2023, 4:19:57 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 添加精华消息

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/content/pins/put_pins_message.html
> 官方“上次更新”：11/22/2023, 4:19:57 PM

## 接口

## 功能描述

用于添加子频道 `channel_id` 内的精华消息。

-   精华消息在一个子频道内最多只能创建 `20` 条。
-   只有可见的消息才能被设置为精华消息。
-   接口返回对象中 `message_ids` 为当前请求后子频道内所有精华消息 `message_id` 数组。

## Content-Type

## 返回

返回 [PinsMessage](/wiki/develop/api-v2/server-inter/channel/content/pins/model.html#PinsMessage) 对象。

## 错误码

详见[错误码](/wiki/develop/api-v2/openapi/error/error.html)。

## 示例

请求数据包

响应数据包
