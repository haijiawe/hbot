---
source: https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/content/forum/get_thread.html
title: 获取帖子详情
last_updated: 11/22/2023, 4:19:57 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取帖子详情

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/content/forum/get_thread.html
> 官方“上次更新”：11/22/2023, 4:19:57 PM

## 接口

## 功能描述

-   该接口用于获取子频道下的帖子详情。

注意

-   公域机器人暂不支持申请，仅私域机器人可用，选择私域机器人后默认开通。
-   注意: 开通后需要先将机器人从频道移除，然后重新添加，方可生效。

## Content-Type

## 返回

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| thread | [ThreadInfo](/wiki/develop/api-v2/server-inter/channel/content/forum/model.html#ThreadInfo) | 帖子详情对象（返回值里面的content字段，可参照[RichText](/wiki/develop/api-v2/server-inter/channel/content/forum/model.html#RichText)结构） |

## 错误码

详见[错误码](/wiki/develop/api-v2/openapi/error/error.html)。

## 示例
