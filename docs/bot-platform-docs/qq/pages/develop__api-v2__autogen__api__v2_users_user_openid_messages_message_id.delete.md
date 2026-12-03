---
source: https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/v2_users_user_openid_messages_message_id.delete.html
title: 撤回单聊消息
last_updated: 7/22/2026, 6:23:09 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 撤回单聊消息

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/autogen/api/v2_users_user_openid_messages_message_id.delete.html
> 官方“上次更新”：7/22/2026, 6:23:09 PM

撤回机器人发送给当前用户的消息。发送超过 2 分钟的消息不可撤回。 成功返回 HTTP 200，无响应体。

-   发送超出 **2 分钟**的消息不可撤回

## 请求

### 基础信息

| 字段 | 值 |
| --- | --- |
| HTTP URL | /v2/users/{user\_openid}/messages/{message\_id} |
| HTTP Method | DELETE |
| 接口频率限制 | 10 QPS |

## 路径参数

| 名称 | 类型 | 必填 | 描述 |
| --- | --- | --- | --- |
| user\_openid | string | 是 | 用户 OpenID |
| message\_id | string | 是 | 消息 ID |

### 请求示例

**示例1**

## 响应

无

## 响应示例

**示例1**

### 错误码

| 错误码 | 描述 | 排查建议 |
| --- | --- | --- |
| 306009 | 用户openid无效 | 请检查user\_openid是否正确 |
| 40061001 | 请求参数无效 | 请检查请求参数格式 |
| 40061002 | 请求参数msgid无效 | 请检查msgid格式是否正确 |
| 40064004 | 已超出消息撤回时限 | 消息发送超过2分钟后不可撤回 |
