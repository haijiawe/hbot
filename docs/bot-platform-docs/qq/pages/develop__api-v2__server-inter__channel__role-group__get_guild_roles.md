---
source: https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/role-group/get_guild_roles.html
title: 获取频道身份组列表
last_updated: 11/22/2023, 4:19:57 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取频道身份组列表

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/role-group/get_guild_roles.html
> 官方“上次更新”：11/22/2023, 4:19:57 PM

## 接口

## 功能描述

用于获取 `guild_id`指定的频道下的身份组列表。

## Content-Type

## 返回

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| guild\_id | string | 频道 ID |
| roles | [Role](/wiki/develop/api-v2/server-inter/channel/role/member/role_model.html#role) 对象数组 | 一组频道身份组对象 |
| role\_num\_limit | string | 默认分组上限 |

## 错误码

详见[错误码](/wiki/develop/api-v2/openapi/error/error.html)。

## 示例

请求数据包

响应数据包
