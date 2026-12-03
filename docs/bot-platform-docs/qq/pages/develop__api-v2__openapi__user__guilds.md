---
source: https://bot.q.qq.com/wiki/develop/api-v2/openapi/user/guilds.html
title: 获取用户频道列表
last_updated: 11/22/2023, 4:19:57 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取用户频道列表

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/openapi/user/guilds.html
> 官方“上次更新”：11/22/2023, 4:19:57 PM

### 接口

### 功能描述

用于获取当前用户（机器人）所加入的频道列表，支持分页。

当 `HTTP Authorization` 中填入 `Bot Token` 是获取机器人的数据，填入 `Bearer Token` 则获取用户的数据。 [票据说明](/wiki/develop/api-v2/#票据)。

### Content-Type

### 参数

| 字段名 | 类型 | 描述 | 要求 |
| --- | --- | --- | --- |
| before | string | 读此 guild id 之前的数据 | before 设置时， 先反序，再分页 |
| after | string | 读此 guild id 之后的数据 | after 和 before 同时设置时， after 参数无效 |
| limit | int | 每次拉取多少条数据 | 默认 100, 最大 100 |

### 返回

返回 [Guild](/wiki/develop/api-v2/openapi/guild/model.html#guild) 对象数组。

### 错误码

详见[错误码](/wiki/develop/api-v2/openapi/error/error.html)。

### 示例

响应数据包
