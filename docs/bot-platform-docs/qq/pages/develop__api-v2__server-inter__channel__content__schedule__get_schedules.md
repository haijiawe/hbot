---
source: https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/content/schedule/get_schedules.html
title: 获取频道日程列表
last_updated: 11/22/2023, 4:19:57 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取频道日程列表

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/content/schedule/get_schedules.html
> 官方“上次更新”：11/22/2023, 4:19:57 PM

## 接口

## 功能描述

用于获取`channel_id`指定的子频道中当天的日程列表。

-   若带了参数 `since`，则返回结束时间在 `since` 之后的日程列表；若未带参数 `since`，则默认返回当天的日程列表。

## Content-Type

## 参数

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| since | uint64 | 起始时间戳(**ms**) |

## 返回

返回 [Schedule](/wiki/develop/api-v2/server-inter/channel/content/schedule/model.html#schedule) 对象数组。

## 错误码

详见[错误码](/wiki/develop/api-v2/openapi/error/error.html)。

## 示例

请求数据包

响应数据包
