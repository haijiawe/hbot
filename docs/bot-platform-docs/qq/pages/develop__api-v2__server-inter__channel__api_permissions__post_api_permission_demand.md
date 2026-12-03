---
source: https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/api_permissions/post_api_permission_demand.html
title: 发送机器人在频道接口权限的授权链接
last_updated: 5/20/2026, 8:38:10 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 发送机器人在频道接口权限的授权链接

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/api_permissions/post_api_permission_demand.html
> 官方“上次更新”：5/20/2026, 8:38:10 PM

## 接口

## 功能描述

用于创建 API 接口权限授权链接，该链接指向`guild_id`对应的频道 。

-   每天只能在一个频道内发 `3` 条（默认值）频道权限授权链接。

## 示例图

![创建频道API接口权限授权](https://qq-ai.cdn-go.cn/web/bot-docs/-/v1.52.0/assets/img/post_api_permission_demand.0e7274cb.png)

## Content-Type

## 参数

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| channel\_id | string | 授权链接发送的子频道 id |
| api\_identify | [APIPermissionDemandIdentify](/wiki/develop/api-v2/server-inter/channel/api_permissions/model.html#APIPermissionDemandIdentify) 对象 | api 权限需求标识对象 |
| desc | string | 机器人申请对应的 API 接口权限后可以使用功能的描述 |

## 返回

返回[APIPermissionDemand](/wiki/develop/api-v2/server-inter/channel/api_permissions/model.html#APIPermissionDemand) 对象。

## 错误码

详见[错误码](/wiki/develop/api-v2/openapi/error/error.html)。

## 示例

请求数据包

响应数据包
