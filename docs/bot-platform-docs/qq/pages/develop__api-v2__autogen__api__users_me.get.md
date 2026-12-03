---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/users_me.get.html
title: 获取机器人详情
last_updated: 7/22/2026, 6:23:09 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取机器人详情

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/users_me.get.html
> 官方“上次更新”：7/22/2026, 6:23:09 PM

获取当前用户（机器人）的详情信息。

-   union\_openid 和 union\_user\_account 需特殊申请并配置后才会返回
-   这两个字段仅在单独拉取 member 信息时提供

## 请求

### 基础信息

| 字段 | 值 |
| --- | --- |
| HTTP URL | /users/@me |
| HTTP Method | GET |
| 接口频率限制 | 50 QPS |

### 请求示例

**获取当前用户信息**

## 响应

### 响应体

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 用户 ID |
| username | string | 用户名 |
| avatar | string | 头像 URL |
| bot | boolean | 是否为机器人 |
| union\_openid | string | 跨应用统一用户 OpenID（需特殊申请） |
| union\_user\_account | string | 跨应用统一用户账号（需特殊申请） |

## 响应示例

**获取当前用户信息成功**
