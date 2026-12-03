---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/guilds_guild_id.get.html
title: 获取频道详情
last_updated: 7/22/2026, 6:23:09 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取频道详情

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/guilds_guild_id.get.html
> 官方“上次更新”：7/22/2026, 6:23:09 PM

获取指定频道的基本信息。

## 请求

### 基础信息

| 字段 | 值 |
| --- | --- |
| HTTP URL | /guilds/{guild\_id} |
| HTTP Method | GET |
| 接口频率限制 | 50 QPS |

## 路径参数

| 名称 | 类型 | 必填 | 描述 |
| --- | --- | --- | --- |
| guild\_id | string | 是 |  |

### 请求示例

**示例1**

## 响应

### 响应体

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 频道 ID |
| name | string | 频道名称 |
| icon | string | 频道头像 URL |
| owner\_id | string | 创建者用户 ID |
| owner | boolean | 当前机器人是否为创建者 |
| member\_count | integer | 成员数 |
| max\_members | integer | 最大成员数 |
| description | string | 频道描述 |
| joined\_at | string | 加入时间，ISO8601 格式 |

## 响应示例

**示例1**
