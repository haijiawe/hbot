---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/users_me_guilds.get.html
title: 获取机器人频道列表
last_updated: 9/16/2026, 8:01:05 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取机器人频道列表

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/users_me_guilds.get.html
> 官方“上次更新”：9/16/2026, 8:01:05 PM

获取当前用户（机器人）所加入的频道列表，支持分页。 Bot Token 获取机器人数据，Bearer Token 获取用户数据。

-   limit 默认 100，最大 100

## 请求

### 基础信息

| 字段 | 值 |
| --- | --- |
| HTTP URL | /users/@me/guilds |
| HTTP Method | GET |
| 接口频率限制 | 50 QPS |

### 查询参数

| 名称 | 类型 | 必填 | 描述 |
| --- | --- | --- | --- |
| before | string | 否 | 读取此 guild\_id 之前的数据。设置时先反序再分页 |
| after | string | 否 | 读取此 guild\_id 之后的数据。与 before 同时设置时 after 无效 |
| limit | integer | 否 | 每次拉取条数，默认 100，最大 100 |

### 请求示例

**获取当前用户频道列表**

## 响应

### 响应体

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| guilds | \[\][GuildInfo](#schema-guildinfo) |  |

**GuildInfo**

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 频道 ID |
| name | string | 频道名称 |
| icon | string | 频道头像 URL |
| owner\_id | string | 频道创建者 ID |
| owner | boolean | 当前用户是否为频道创建者 |
| joined\_at | string | 加入时间，ISO8601 格式 |
| member\_count | integer | 频道成员数 |
| max\_members | integer | 频道成员上限 |
| description | string | 频道简介 |

## 响应示例

**获取机器人加入的频道列表成功**
