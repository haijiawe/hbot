---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/gateway.get.html
title: 获取通用 WSS 接入点
last_updated: 7/22/2026, 6:23:09 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取通用 WSS 接入点

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/gateway.get.html
> 官方“上次更新”：7/22/2026, 6:23:09 PM

获取 WSS 接入地址，通过该地址可建立 WebSocket 长连接。

## 请求

### 基础信息

| 字段 | 值 |
| --- | --- |
| HTTP URL | /gateway |
| HTTP Method | GET |
| 接口频率限制 | 2 QPM / 10 QPM burst |

### 请求示例

**获取通用WSS接入点**

## 响应

### 响应体

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| url | string | WebSocket 连接地址 |

## 响应示例

**获取WSS网关地址成功**
