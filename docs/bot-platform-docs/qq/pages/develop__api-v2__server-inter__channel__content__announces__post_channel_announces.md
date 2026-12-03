---
source: https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/content/announces/post_channel_announces.html
title: 创建子频道公告（2022年3月15日后废弃）
last_updated: 11/22/2023, 4:19:57 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 创建子频道公告（2022年3月15日后废弃）

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/content/announces/post_channel_announces.html
> 官方“上次更新”：11/22/2023, 4:19:57 PM

## 接口

## 功能描述

用于将子频道 `channel_id` 内的某条消息设置为子频道公告。

-   **此接口在 APP `v8.8.65` 后不保证完全兼容并且2022年3月15日后会废弃，如需此功能请使用 [添加精华消息](/wiki/develop/api-v2/server-inter/channel/content/pins/put_pins_message.html)**

## Content-Type

## 参数

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| message\_id | string | 消息 id |

## 返回

返回[Announces](/wiki/develop/api-v2/server-inter/channel/content/announces/model.html#Announces) 对象。

## 错误码

详见[错误码](/wiki/develop/api-v2/openapi/error/error.html)。

## 示例

请求数据包

响应数据包
