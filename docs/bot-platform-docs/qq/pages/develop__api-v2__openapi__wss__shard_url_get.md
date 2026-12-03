---
source: https://bot.q.qq.com/wiki/develop/api-v2/openapi/wss/shard_url_get.html
title: 获取带分片 WSS 接入点
last_updated: 7/30/2026, 10:21:27 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取带分片 WSS 接入点

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/openapi/wss/shard_url_get.html
> 官方“上次更新”：7/30/2026, 10:21:27 PM

### 接口

### 功能描述

用于获取 WSS 接入地址及相关信息，通过该地址可建立 `websocket` 长连接。相关信息包括：

-   建议的分片数。
-   目前连接数使用情况。

### Content-Type

### 返回

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| url | string | WebSocket 的连接地址 |
| shards | int | 建议的 shard 数 |
| session\_start\_limit | [SessionStartLimit](#sessionstartlimit) | 创建 Session 限制信息 |

### SessionStartLimit

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| total | int | 每 24 小时可创建 Session 数 |
| remaining | int | 目前还可以创建的 Session 数 |
| reset\_after | int | 重置计数的剩余时间(ms) |
| max\_concurrency | int | 每 5s 可以创建的 Session 数 |

### 错误码

详见[错误码](/wiki/develop/api-v2/openapi/error/error.html)。

### 示例
