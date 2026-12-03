---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/v2_generate_url_link.post.html
title: 生成分享链接
last_updated: 9/16/2026, 8:01:05 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 生成分享链接

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/v2_generate_url_link.post.html
> 官方“上次更新”：9/16/2026, 8:01:05 PM

生成机器人分享链接，用于邀请用户添加机器人为好友。

生成带自定义参数的机器人分享链接，用于邀请用户添加机器人为好友。用户通过该链接添加机器人时，callback\_data 参数会透传给开发者。callback\_data 最长 32 字符。

## 请求

### 基础信息

| 字段 | 值 |
| --- | --- |
| HTTP URL | /v2/generate\_url\_link |
| HTTP Method | POST |
| 接口频率限制 | 50 QPS |

## 请求体

| 名称 | 类型 | 必填 | 描述 |
| --- | --- | --- | --- |
| callback\_data | string | 否 | 回传给机器人后台的数据 |

### 请求示例

**生成分享链接**

## 响应

### 响应体

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| data | [Data](#schema-data) |  |

**Data**

| 名称 | 类型 | 描述 |
| --- | --- | --- |
| url | string | 生成的分享链接 |

## 响应示例

**生成分享链接成功**

### 错误码

| 错误码 | 描述 | 排查建议 |
| --- | --- | --- |
| 10001 | 请求参数异常 | 请检查请求参数是否正确 |
| 10002 | 请求头异常 | 请检查请求头是否正确 |
| 10003 | 查询机器人信息异常 | 请确认机器人是否存在 |
| 10044 | 从协议头获取uin失败 | 请检查 Authorization Header 是否正确 |
| 11004 | 生成分享ARK失败 | 请稍后重试 |
