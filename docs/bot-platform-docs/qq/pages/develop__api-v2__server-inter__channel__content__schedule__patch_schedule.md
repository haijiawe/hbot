---
source: https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/content/schedule/patch_schedule.html
title: 修改日程
last_updated: 11/22/2023, 4:19:57 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 修改日程

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/content/schedule/patch_schedule.html
> 官方“上次更新”：11/22/2023, 4:19:57 PM

## 接口

## 功能描述

用于修改日程子频道 `channel_id` 下 `schedule_id` 指定的日程的详情。

-   要求操作人具有`管理频道`的权限，如果是机器人，则需要将机器人设置为管理员。

## Content-Type

## 参数

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| schedule | [Schedule](/wiki/develop/api-v2/server-inter/channel/content/schedule/model.html#schedule) | 日程对象，不需要带 id |

## 返回

返回 [Schedule](/wiki/develop/api-v2/server-inter/channel/content/schedule/model.html#schedule) 对象。

## 错误码

详见[错误码](/wiki/develop/api-v2/openapi/error/error.html)。

## 示例

请求数据包

响应数据包
