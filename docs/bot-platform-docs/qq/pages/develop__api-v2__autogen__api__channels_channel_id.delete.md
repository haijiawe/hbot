---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/channels_channel_id.delete.html
title: 删除子频道
last_updated: 7/22/2026, 6:23:09 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 删除子频道

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/channels_channel_id.delete.html
> 官方“上次更新”：7/22/2026, 6:23:09 PM

删除子频道。需要管理员权限。成功返回 HTTP 200。

需要管理员权限。私域接口，删除成功后会触发 CHANNEL\_DELETE 事件。子频道删除后无法恢复。

## 请求

### 基础信息

| 字段 | 值 |
| --- | --- |
| HTTP URL | /channels/{channel\_id} |
| HTTP Method | DELETE |
| 接口频率限制 | 50 QPS |

## 路径参数

| 名称 | 类型 | 必填 | 描述 |
| --- | --- | --- | --- |
| channel\_id | string | 是 |  |

### 请求示例

**示例1**

## 响应

无

## 响应示例

**示例1**
